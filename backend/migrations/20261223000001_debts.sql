-- When the unpaid part of a posted invoice is due. Rows describe the debt left when they were
-- written; later payments settle the earliest dates first (see open_installments).
CREATE TABLE debt_installments (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id     uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    due_date    date NOT NULL,
    amount      numeric(18,2) NOT NULL CHECK (amount > 0),
    created_by  uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT debt_installments_sale_due_key UNIQUE (sale_id, due_date)
);
CREATE INDEX debt_installments_due_idx ON debt_installments (due_date);

CREATE FUNCTION debt_installments_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.created_by, ARRAY['ADMIN', 'STORE_MANAGER']::user_role[], 'debt planner');
    IF NOT EXISTS (SELECT 1 FROM sales WHERE id = NEW.sale_id AND status = 'POSTED') THEN
        RAISE EXCEPTION 'payment dates belong to posted invoices'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'allocation_state';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER debt_installments_guard BEFORE INSERT ON debt_installments
    FOR EACH ROW EXECUTE FUNCTION debt_installments_guard();
CREATE TRIGGER debt_installments_no_update BEFORE UPDATE ON debt_installments
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER debt_installments_audit AFTER INSERT OR UPDATE OR DELETE ON debt_installments
    FOR EACH ROW EXECUTE FUNCTION audit_row();

-- What remains on each date. The first date also carries any balance the plan does not cover,
-- which happens when a payment is reversed after the plan was written.
CREATE VIEW open_installments AS
SELECT id, sale_id, due_date, amount, created_at,
       (CASE WHEN is_first THEN greatest(balance - later, 0)
             ELSE least(amount, greatest(balance - later, 0)) END)::numeric(18,2) AS outstanding
  FROM (SELECT i.id, i.sale_id, i.due_date, i.amount, i.created_at, ib.balance,
               coalesce(sum(i.amount) OVER (PARTITION BY i.sale_id ORDER BY i.due_date DESC
                                            ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS later,
               row_number() OVER (PARTITION BY i.sale_id ORDER BY i.due_date) = 1 AS is_first
          FROM debt_installments i JOIN invoice_balances ib ON ib.sale_id = i.sale_id) x;

-- At commit, every posted invoice that is not fully paid must say when the rest is due.
CREATE FUNCTION debt_is_dated() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    sales_to_check uuid[];
BEGIN
    IF TG_TABLE_NAME = 'sales' THEN
        sales_to_check := ARRAY[NEW.id];
    ELSIF TG_TABLE_NAME = 'payments' THEN
        sales_to_check := ARRAY(SELECT sale_id FROM payment_allocations WHERE payment_id = NEW.id);
    ELSE
        sales_to_check := ARRAY[OLD.sale_id];
    END IF;
    IF EXISTS (SELECT 1 FROM invoice_balances ib
                WHERE ib.sale_id = ANY (sales_to_check) AND ib.balance > 0
                  AND NOT EXISTS (SELECT 1 FROM debt_installments i WHERE i.sale_id = ib.sale_id)) THEN
        RAISE EXCEPTION 'an unpaid invoice needs a payment date'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'due_date_required';
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER sales_debt_is_dated AFTER UPDATE ON sales
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION debt_is_dated();
CREATE CONSTRAINT TRIGGER payments_debt_is_dated AFTER UPDATE ON payments
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION debt_is_dated();
CREATE CONSTRAINT TRIGGER debt_installments_debt_is_dated AFTER DELETE ON debt_installments
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION debt_is_dated();

-- One row per reminder and recipient, so nobody is emailed twice about the same date.
CREATE TABLE debt_reminders (
    sale_id    uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    due_date   date NOT NULL,
    remind_on  date NOT NULL,
    recipient  text NOT NULL,
    sent_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (sale_id, due_date, remind_on, recipient)
);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT SELECT, INSERT, DELETE ON debt_installments, debt_reminders TO elosung_app;
        GRANT SELECT ON open_installments TO elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON debt_installments, debt_reminders, open_installments TO elosung_readonly;
    END IF;
END $$;
