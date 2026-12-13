-- Audit ---------------------------------------------------------------------
-- The API sets app.actor_id / app.request_id / app.ip with SET LOCAL in every transaction.
-- Changes made without them (e.g. direct SQL) are still recorded with the database user.

CREATE FUNCTION audit_row() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE
    redact text[] := ARRAY['password_hash', 'refresh_token_hash', 'token_hash', 'request_hash', 'response_body'];
    o jsonb;
    n jsonb;
    actor text := nullif(current_setting('app.actor_id', true), '');
    ip text := nullif(current_setting('app.ip', true), '');
BEGIN
    IF TG_OP <> 'INSERT' THEN o := to_jsonb(OLD) - redact; END IF;
    IF TG_OP <> 'DELETE' THEN n := to_jsonb(NEW) - redact; END IF;
    IF TG_OP = 'UPDATE' AND o = n THEN
        RETURN NULL;
    END IF;
    INSERT INTO audit_log (actor_id, db_user, action, table_name, row_id, old_values, new_values, ip_address, request_id)
    VALUES (actor::uuid, session_user, TG_OP, TG_TABLE_NAME,
            coalesce(n ->> 'id', o ->> 'id', n ->> 'key', o ->> 'key'),
            o, n, ip::inet, nullif(current_setting('app.request_id', true), ''));
    RETURN NULL;
END $$;

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'stores','users','auth_sessions','auth_tokens','categories','products','product_prices',
        'customers','suppliers','purchases','batches','transfers','transfer_items',
        'proformas','proforma_items','sales','sale_items','sale_item_batches','discount_requests',
        'sale_reversals','payments','payment_allocations','payment_reversals',
        'expense_categories','expenses','settings']
    LOOP
        EXECUTE format('CREATE TRIGGER %I_audit AFTER INSERT OR UPDATE OR DELETE ON %I
                        FOR EACH ROW EXECUTE FUNCTION audit_row()', t, t);
    END LOOP;
END $$;
-- stock_movements is itself an append-only ledger with actor_id; it is not duplicated into audit_log.

-- Views (calculated, never stored) -------------------------------------------

CREATE VIEW invoice_balances AS
SELECT s.id AS sale_id, s.number, s.customer_id, s.store_id, s.posted_at, s.total,
       coalesce(paid.amount, 0) AS paid,
       s.total - coalesce(paid.amount, 0) AS balance,
       CASE WHEN coalesce(paid.amount, 0) = 0 THEN 'UNPAID'
            WHEN coalesce(paid.amount, 0) < s.total THEN 'PARTIAL'
            ELSE 'PAID' END AS payment_state
  FROM sales s
  LEFT JOIN LATERAL (
      SELECT sum(a.amount) AS amount
        FROM payment_allocations a JOIN payments p ON p.id = a.payment_id
       WHERE a.sale_id = s.id AND p.status = 'POSTED'
  ) paid ON true
 WHERE s.status = 'POSTED';

CREATE VIEW customer_debts AS
SELECT customer_id, sum(balance) AS debt, count(*) FILTER (WHERE balance > 0) AS open_invoices
  FROM invoice_balances
 GROUP BY customer_id;

CREATE VIEW product_availability AS
SELECT p.id AS product_id, coalesce(sum(ss.quantity) FILTER (WHERE st.is_active), 0) AS quantity
  FROM products p
  LEFT JOIN batches b ON b.product_id = p.id
  LEFT JOIN store_stock ss ON ss.batch_id = b.id
  LEFT JOIN stores st ON st.id = ss.store_id
 GROUP BY p.id;

CREATE VIEW store_product_stock AS
SELECT ss.store_id, b.product_id, sum(ss.quantity) AS quantity
  FROM store_stock ss JOIN batches b ON b.id = ss.batch_id
 GROUP BY ss.store_id, b.product_id;

CREATE VIEW proforma_line_progress AS
SELECT pi.id AS proforma_item_id, pi.proforma_id, pi.qty AS quoted,
       coalesce(sum(si.qty) FILTER (WHERE s.status = 'POSTED'), 0) AS converted
  FROM proforma_items pi
  LEFT JOIN sale_items si ON si.proforma_item_id = pi.id
  LEFT JOIN sales s ON s.id = si.sale_id
 GROUP BY pi.id;

CREATE VIEW proforma_status AS
SELECT p.id AS proforma_id,
       CASE
         WHEN p.cancelled_at IS NOT NULL THEN 'CANCELLED'
         WHEN bool_and(l.converted >= l.quoted) THEN 'CONVERTED'
         WHEN p.valid_until <= now() THEN 'EXPIRED'
         WHEN bool_or(l.converted > 0) THEN 'PARTIALLY_CONVERTED'
         ELSE 'PENDING'
       END AS status
  FROM proformas p JOIN proforma_line_progress l ON l.proforma_id = p.id
 GROUP BY p.id;

-- Ledger sum vs cached stock: must always return zero rows.
CREATE VIEW stock_reconciliation AS
SELECT coalesce(ss.store_id, m.store_id) AS store_id, coalesce(ss.batch_id, m.batch_id) AS batch_id,
       ss.quantity AS cached, m.ledger
  FROM store_stock ss
  FULL JOIN (SELECT store_id, batch_id, sum(qty_change) AS ledger
               FROM stock_movements GROUP BY store_id, batch_id) m
    ON m.store_id = ss.store_id AND m.batch_id = ss.batch_id
 WHERE ss.quantity IS DISTINCT FROM m.ledger;

-- Grants --------------------------------------------------------------------
-- Roles are created by deploy/db/init-roles.sql; grants apply only where they exist.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT USAGE ON SCHEMA public TO elosung_app;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO elosung_app;
        REVOKE UPDATE, DELETE ON audit_log, stock_movements FROM elosung_app;
        IF to_regclass('_sqlx_migrations') IS NOT NULL THEN
            REVOKE ALL ON _sqlx_migrations FROM elosung_app;
        END IF;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT USAGE ON SCHEMA public TO elosung_readonly;
        GRANT SELECT ON ALL TABLES IN SCHEMA public TO elosung_readonly;
        REVOKE SELECT ON auth_sessions, auth_tokens, idempotency_keys FROM elosung_readonly;
    END IF;
END $$;

-- Defaults ------------------------------------------------------------------

INSERT INTO settings (key, value) VALUES
    ('proforma.validity_days', '30'),
    ('currency', '"RWF"'),
    ('timezone', '"Africa/Kigali"');
