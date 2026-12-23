-- Helpers -------------------------------------------------------------------

CREATE FUNCTION set_updated_at() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END $$;

CREATE FUNCTION reject_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% on % is not allowed', TG_OP, TG_TABLE_NAME
        USING ERRCODE = 'integrity_constraint_violation', HINT = 'append_only';
END $$;

CREATE FUNCTION actor_role(p_user uuid) RETURNS user_role LANGUAGE sql STABLE AS $$
    SELECT role FROM users WHERE id = p_user AND is_active
$$;

CREATE FUNCTION assert_role(p_user uuid, p_roles user_role[], p_what text) RETURNS void
LANGUAGE plpgsql STABLE AS $$
BEGIN
    IF p_user IS NULL THEN
        RETURN;
    END IF;
    IF actor_role(p_user) IS NULL OR NOT (actor_role(p_user) = ANY (p_roles)) THEN
        RAISE EXCEPTION '% must be an active user with role %', p_what, p_roles
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'role_mismatch';
    END IF;
END $$;

-- An ADMIN, or a STORE_MANAGER assigned to p_store.
CREATE FUNCTION assert_store_operator(p_user uuid, p_store uuid, p_what text) RETURNS void
LANGUAGE plpgsql STABLE AS $$
DECLARE
    r user_role;
    s uuid;
BEGIN
    SELECT role, store_id INTO r, s FROM users WHERE id = p_user AND is_active;
    IF r = 'ADMIN' OR (r = 'STORE_MANAGER' AND s = p_store) THEN
        RETURN;
    END IF;
    RAISE EXCEPTION '% must be an admin or a manager of the store', p_what
        USING ERRCODE = 'integrity_constraint_violation', HINT = 'store_scope';
END $$;

-- The main store only receives purchases and distributes stock.
CREATE FUNCTION assert_trading_store(p_store uuid, p_what text) RETURNS void
LANGUAGE plpgsql STABLE AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM stores WHERE id = p_store AND store_type = 'MAIN') THEN
        RAISE EXCEPTION '% cannot be recorded in the main store', p_what
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'main_store_no_trade';
    END IF;
END $$;

CREATE FUNCTION next_document_number(p_prefix text) RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    y int := extract(year FROM (now() AT TIME ZONE 'Africa/Kigali'))::int;
    v int;
BEGIN
    INSERT INTO document_sequences (prefix, year, last_value) VALUES (p_prefix, y, 1)
    ON CONFLICT (prefix, year) DO UPDATE SET last_value = document_sequences.last_value + 1
    RETURNING last_value INTO v;
    RETURN format('%s-%s-%s', p_prefix, y, lpad(v::text, 6, '0'));
END $$;

-- updated_at ----------------------------------------------------------------

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['stores','users','categories','products','customers','suppliers',
                             'purchases','sales','expense_categories']
    LOOP
        EXECUTE format('CREATE TRIGGER %I_updated_at BEFORE UPDATE ON %I
                        FOR EACH ROW EXECUTE FUNCTION set_updated_at()', t, t);
    END LOOP;
END $$;

-- Append-only tables --------------------------------------------------------

CREATE TRIGGER stock_movements_append_only BEFORE UPDATE OR DELETE ON stock_movements
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER audit_log_append_only BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER audit_log_no_truncate BEFORE TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION reject_change();
CREATE TRIGGER stock_movements_no_truncate BEFORE TRUNCATE ON stock_movements
    FOR EACH STATEMENT EXECUTE FUNCTION reject_change();
CREATE TRIGGER product_prices_no_delete BEFORE DELETE ON product_prices
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER batches_immutable BEFORE UPDATE OR DELETE ON batches
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER transfer_items_immutable BEFORE UPDATE OR DELETE ON transfer_items
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER proforma_items_immutable BEFORE UPDATE OR DELETE ON proforma_items
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER payment_allocations_immutable BEFORE UPDATE OR DELETE ON payment_allocations
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER sale_reversals_immutable BEFORE UPDATE OR DELETE ON sale_reversals
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER payment_reversals_immutable BEFORE UPDATE OR DELETE ON payment_reversals
    FOR EACH ROW EXECUTE FUNCTION reject_change();

-- Master data is deactivated, never deleted.
DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['stores','users','categories','products','customers','suppliers',
                             'expense_categories','proformas','transfers','payments','expenses']
    LOOP
        EXECUTE format('CREATE TRIGGER %I_no_delete BEFORE DELETE ON %I
                        FOR EACH ROW EXECUTE FUNCTION reject_change()', t, t);
    END LOOP;
END $$;

-- Prices: only the end of an open period may be set, once.
CREATE FUNCTION product_prices_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM assert_role(NEW.set_by, ARRAY['ADMIN']::user_role[], 'price setter');
        RETURN NEW;
    END IF;
    IF OLD.valid_to IS NOT NULL
       OR (to_jsonb(NEW) - 'valid_to') <> (to_jsonb(OLD) - 'valid_to') THEN
        RAISE EXCEPTION 'a price may only be closed by setting valid_to once'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'price_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER product_prices_guard BEFORE INSERT OR UPDATE ON product_prices
    FOR EACH ROW EXECUTE FUNCTION product_prices_guard();

-- At commit, every product must have an open selling price.
CREATE FUNCTION products_have_price() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    pid uuid;
BEGIN
    IF TG_TABLE_NAME = 'products' THEN
        pid := NEW.id;
    ELSE
        pid := NEW.product_id;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM product_prices WHERE product_id = pid AND valid_to IS NULL) THEN
        RAISE EXCEPTION 'product % needs a selling price', pid
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'price_required';
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER products_have_price AFTER INSERT ON products
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION products_have_price();
CREATE CONSTRAINT TRIGGER product_prices_keep_open AFTER UPDATE ON product_prices
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION products_have_price();

-- Customers link only to CUSTOMER logins.
CREATE FUNCTION customers_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.user_id, ARRAY['CUSTOMER']::user_role[], 'customer login');
    IF TG_OP = 'UPDATE' AND OLD.user_id IS NOT NULL AND NEW.user_id IS DISTINCT FROM OLD.user_id THEN
        RAISE EXCEPTION 'a customer login cannot be relinked'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'customer_relink';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER customers_guard BEFORE INSERT OR UPDATE ON customers
    FOR EACH ROW EXECUTE FUNCTION customers_guard();

-- A user's role cannot change once it has been referenced by business records.
CREATE FUNCTION users_role_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.role IS DISTINCT FROM OLD.role THEN
        RAISE EXCEPTION 'user role cannot be changed; deactivate and create a new account'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'role_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER users_role_guard BEFORE UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION users_role_guard();

-- Stock ---------------------------------------------------------------------

-- store_stock is maintained only by stock_movements.
CREATE FUNCTION store_stock_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF pg_trigger_depth() < 2 THEN
        RAISE EXCEPTION 'store_stock is changed only by inserting stock_movements'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'stock_via_ledger';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END $$;
CREATE TRIGGER store_stock_guard BEFORE INSERT OR UPDATE OR DELETE ON store_stock
    FOR EACH ROW EXECUTE FUNCTION store_stock_guard();

CREATE FUNCTION stock_movements_apply() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    new_qty numeric(18,3);
    ok boolean;
BEGIN
    -- Each movement must point at a matching document in the state where that movement is legal.
    ok := CASE NEW.movement_type
        WHEN 'RECEIPT' THEN EXISTS (SELECT 1 FROM purchases p JOIN batches b ON b.purchase_id = p.id
                                    WHERE p.id = NEW.ref_id AND b.id = NEW.batch_id
                                      AND p.store_id = NEW.store_id AND p.status = 'DRAFT')
        WHEN 'RECEIPT_REVERSAL' THEN EXISTS (SELECT 1 FROM purchases p JOIN batches b ON b.purchase_id = p.id
                                    WHERE p.id = NEW.ref_id AND b.id = NEW.batch_id
                                      AND p.store_id = NEW.store_id AND p.status = 'REVERSED')
        WHEN 'TRANSFER_OUT' THEN EXISTS (SELECT 1 FROM transfers t JOIN transfer_items i ON i.transfer_id = t.id
                                    WHERE t.id = NEW.ref_id AND i.batch_id = NEW.batch_id
                                      AND t.from_store_id = NEW.store_id AND t.status = 'POSTED')
        WHEN 'TRANSFER_IN' THEN EXISTS (SELECT 1 FROM transfers t JOIN transfer_items i ON i.transfer_id = t.id
                                    WHERE t.id = NEW.ref_id AND i.batch_id = NEW.batch_id
                                      AND t.to_store_id = NEW.store_id AND t.status = 'POSTED')
        WHEN 'TRANSFER_REVERSAL' THEN EXISTS (SELECT 1 FROM transfers t JOIN transfer_items i ON i.transfer_id = t.id
                                    WHERE t.id = NEW.ref_id AND i.batch_id = NEW.batch_id
                                      AND NEW.store_id IN (t.from_store_id, t.to_store_id) AND t.status = 'REVERSED')
        WHEN 'SALE' THEN EXISTS (SELECT 1 FROM sales s JOIN sale_items si ON si.sale_id = s.id
                                 JOIN sale_item_batches sb ON sb.sale_item_id = si.id
                                 WHERE s.id = NEW.ref_id AND s.store_id = NEW.store_id
                                   AND sb.batch_id = NEW.batch_id AND s.status = 'DRAFT')
        WHEN 'SALE_REVERSAL' THEN EXISTS (SELECT 1 FROM sales s JOIN sale_items si ON si.sale_id = s.id
                                 JOIN sale_item_batches sb ON sb.sale_item_id = si.id
                                 WHERE s.id = NEW.ref_id AND s.store_id = NEW.store_id
                                   AND sb.batch_id = NEW.batch_id AND s.status = 'REVERSED')
        WHEN 'ADJUSTMENT' THEN actor_role(NEW.actor_id) = 'ADMIN'
    END;
    IF NOT coalesce(ok, false) THEN
        RAISE EXCEPTION 'stock movement reference % % does not match store/batch', NEW.ref_type, NEW.ref_id
            USING ERRCODE = 'foreign_key_violation', HINT = 'movement_reference';
    END IF;

    -- CHECK (quantity >= 0) is evaluated on the proposed insert row even when it would
    -- conflict, so update an existing row first and insert only when none exists.
    UPDATE store_stock SET quantity = quantity + NEW.qty_change, updated_at = now()
     WHERE store_id = NEW.store_id AND batch_id = NEW.batch_id
    RETURNING quantity INTO new_qty;
    IF NOT FOUND THEN
        INSERT INTO store_stock (store_id, batch_id, quantity)
        VALUES (NEW.store_id, NEW.batch_id, NEW.qty_change)
        RETURNING quantity INTO new_qty;
    END IF;

    NEW.balance_after := new_qty;
    RETURN NEW;
END $$;
CREATE TRIGGER stock_movements_apply BEFORE INSERT ON stock_movements
    FOR EACH ROW EXECUTE FUNCTION stock_movements_apply();

-- Purchases -----------------------------------------------------------------

CREATE FUNCTION purchases_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM stores WHERE id = NEW.store_id AND store_type = 'MAIN') THEN
        RAISE EXCEPTION 'purchases are received into the main store'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'purchase_main_store';
    END IF;
    PERFORM assert_role(NEW.created_by, ARRAY['ADMIN']::user_role[], 'purchase creator');
    PERFORM assert_role(NEW.posted_by, ARRAY['ADMIN']::user_role[], 'purchase poster');
    IF TG_OP = 'UPDATE' AND OLD.status <> 'DRAFT' THEN
        IF NOT (OLD.status = 'POSTED' AND NEW.status = 'REVERSED')
           OR (to_jsonb(NEW) - 'status' - 'updated_at') <> (to_jsonb(OLD) - 'status' - 'updated_at') THEN
            RAISE EXCEPTION 'posted purchases are immutable'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER purchases_guard BEFORE INSERT OR UPDATE ON purchases
    FOR EACH ROW EXECUTE FUNCTION purchases_guard();

CREATE FUNCTION purchases_no_delete_posted() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.status <> 'DRAFT' THEN
        RAISE EXCEPTION 'posted purchases cannot be deleted'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN OLD;
END $$;
CREATE TRIGGER purchases_no_delete_posted BEFORE DELETE ON purchases
    FOR EACH ROW EXECUTE FUNCTION purchases_no_delete_posted();

CREATE FUNCTION batches_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM purchases WHERE id = NEW.purchase_id AND status = 'DRAFT') THEN
        RAISE EXCEPTION 'batches can only be added to a draft purchase'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER batches_guard BEFORE INSERT ON batches
    FOR EACH ROW EXECUTE FUNCTION batches_guard();

-- Transfers -----------------------------------------------------------------

CREATE FUNCTION transfers_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.created_by, ARRAY['ADMIN']::user_role[], 'transfer creator');
    PERFORM assert_role(NEW.reversed_by, ARRAY['ADMIN']::user_role[], 'transfer reverser');
    IF TG_OP = 'UPDATE' THEN
        IF NOT (OLD.status = 'POSTED' AND NEW.status = 'REVERSED')
           OR (to_jsonb(NEW) - 'status' - 'reversed_by' - 'reversed_at' - 'reversal_reason')
              <> (to_jsonb(OLD) - 'status' - 'reversed_by' - 'reversed_at' - 'reversal_reason') THEN
            RAISE EXCEPTION 'transfers can only be reversed'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER transfers_guard BEFORE INSERT OR UPDATE ON transfers
    FOR EACH ROW EXECUTE FUNCTION transfers_guard();

-- Proformas -----------------------------------------------------------------

CREATE FUNCTION proformas_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.issued_by, ARRAY['ADMIN', 'MARKETER', 'STORE_MANAGER']::user_role[], 'proforma issuer');
    IF TG_OP = 'UPDATE' THEN
        IF OLD.cancelled_at IS NOT NULL
           OR (to_jsonb(NEW) - 'cancelled_at' - 'cancelled_by') <> (to_jsonb(OLD) - 'cancelled_at' - 'cancelled_by') THEN
            RAISE EXCEPTION 'proformas can only be cancelled, once'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER proformas_guard BEFORE INSERT OR UPDATE ON proformas
    FOR EACH ROW EXECUTE FUNCTION proformas_guard();

-- Sales ---------------------------------------------------------------------

-- True when the ledger rows of p_type for the sale equal its batch allocations times p_sign.
CREATE FUNCTION sale_movements_match(p_sale uuid, p_type movement_type, p_sign int) RETURNS boolean
LANGUAGE sql STABLE AS $$
    SELECT NOT EXISTS (
        SELECT 1
          FROM (SELECT sb.batch_id, sum(sb.qty) * p_sign AS qty
                  FROM sale_item_batches sb JOIN sale_items si ON si.id = sb.sale_item_id
                 WHERE si.sale_id = p_sale GROUP BY sb.batch_id) a
          FULL JOIN (SELECT batch_id, sum(qty_change) AS qty
                       FROM stock_movements
                      WHERE ref_type = 'SALE' AND ref_id = p_sale AND movement_type = p_type
                      GROUP BY batch_id) m USING (batch_id)
         WHERE a.qty IS DISTINCT FROM m.qty
    )
$$;

CREATE FUNCTION sales_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    sum_gross numeric(18,2);
    sum_disc  numeric(18,2);
    bad_items int;
    approved  numeric(5,2);
BEGIN
    PERFORM assert_store_operator(NEW.sold_by, NEW.store_id, 'seller');
    PERFORM assert_trading_store(NEW.store_id, 'sales');

    IF TG_OP = 'UPDATE' AND OLD.status = 'REVERSED' THEN
        RAISE EXCEPTION 'reversed sales are immutable'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;

    IF TG_OP = 'UPDATE' AND OLD.status = 'POSTED' THEN
        IF NEW.status <> 'REVERSED'
           OR (to_jsonb(NEW) - 'status' - 'updated_at') <> (to_jsonb(OLD) - 'status' - 'updated_at') THEN
            RAISE EXCEPTION 'posted sales are immutable'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
        END IF;
        IF NOT EXISTS (SELECT 1 FROM sale_reversals WHERE sale_id = NEW.id) THEN
            RAISE EXCEPTION 'a sale reversal record is required'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_required';
        END IF;
        RETURN NEW;
    END IF;

    IF TG_OP = 'INSERT' AND NEW.status <> 'DRAFT' THEN
        RAISE EXCEPTION 'sales are created as drafts'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'draft_first';
    END IF;

    IF TG_OP = 'UPDATE' AND OLD.status = 'DRAFT' AND NEW.status = 'REVERSED' THEN
        RAISE EXCEPTION 'drafts cannot be reversed'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;

    IF TG_OP = 'UPDATE' AND OLD.status = 'DRAFT' AND NEW.status = 'POSTED' THEN
        SELECT coalesce(sum(round(qty * unit_price, 2)), 0), coalesce(sum(discount_amount), 0)
          INTO sum_gross, sum_disc
          FROM sale_items WHERE sale_id = NEW.id;
        IF sum_gross = 0 THEN
            RAISE EXCEPTION 'a sale needs at least one item'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'sale_empty';
        END IF;
        IF NEW.subtotal <> sum_gross OR NEW.discount_amount <> sum_disc THEN
            RAISE EXCEPTION 'sale totals do not match its items'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'sale_totals';
        END IF;
        SELECT count(*) INTO bad_items FROM sale_items si
         WHERE si.sale_id = NEW.id
           AND si.qty IS DISTINCT FROM (SELECT sum(qty) FROM sale_item_batches WHERE sale_item_id = si.id);
        IF bad_items > 0 THEN
            RAISE EXCEPTION 'every sale item must be fully allocated to batches'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'sale_allocation';
        END IF;
        IF NOT sale_movements_match(NEW.id, 'SALE', -1) THEN
            RAISE EXCEPTION 'stock must be deducted for every allocated batch'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'stock_mismatch';
        END IF;
        IF NEW.discount_percent > 0 THEN
            SELECT percent INTO approved FROM discount_requests
             WHERE sale_id = NEW.id AND status = 'APPROVED' AND sale_revision = NEW.revision;
            IF approved IS NULL OR approved <> NEW.discount_percent THEN
                RAISE EXCEPTION 'discount is not approved for this sale revision'
                    USING ERRCODE = 'integrity_constraint_violation', HINT = 'discount_not_approved';
            END IF;
        ELSIF NEW.discount_amount <> 0 THEN
            RAISE EXCEPTION 'discount amount without an approved percentage'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'discount_not_approved';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER sales_guard BEFORE INSERT OR UPDATE ON sales
    FOR EACH ROW EXECUTE FUNCTION sales_guard();

CREATE FUNCTION sales_no_delete_posted() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.status <> 'DRAFT' THEN
        RAISE EXCEPTION 'posted sales cannot be deleted'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN OLD;
END $$;
CREATE TRIGGER sales_no_delete_posted BEFORE DELETE ON sales
    FOR EACH ROW EXECUTE FUNCTION sales_no_delete_posted();

-- Draft changes bump the revision, which invalidates open discount decisions.
CREATE FUNCTION sale_children_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    sid uuid;
    st sale_status;
BEGIN
    IF TG_TABLE_NAME = 'sale_items' THEN
        sid := CASE WHEN TG_OP = 'DELETE' THEN OLD.sale_id ELSE NEW.sale_id END;
    ELSE
        SELECT sale_id INTO sid FROM sale_items
         WHERE id = CASE WHEN TG_OP = 'DELETE' THEN OLD.sale_item_id ELSE NEW.sale_item_id END;
    END IF;
    SELECT status INTO st FROM sales WHERE id = sid FOR UPDATE;
    IF st IS DISTINCT FROM 'DRAFT' THEN
        RAISE EXCEPTION 'items of a posted sale are immutable'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    -- Line-discount allocation at posting time is not a content change.
    IF TG_TABLE_NAME = 'sale_items' AND NOT (
        TG_OP = 'UPDATE'
        AND (to_jsonb(NEW) - 'discount_amount' - 'line_total') = (to_jsonb(OLD) - 'discount_amount' - 'line_total')
    ) THEN
        UPDATE sales SET revision = revision + 1 WHERE id = sid;
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END $$;
CREATE TRIGGER sale_items_guard BEFORE INSERT OR UPDATE OR DELETE ON sale_items
    FOR EACH ROW EXECUTE FUNCTION sale_children_guard();
CREATE TRIGGER sale_item_batches_guard BEFORE INSERT OR UPDATE OR DELETE ON sale_item_batches
    FOR EACH ROW EXECUTE FUNCTION sale_children_guard();

CREATE FUNCTION sales_revision_bump() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.status = 'DRAFT' AND (
        NEW.customer_id IS DISTINCT FROM OLD.customer_id OR
        NEW.store_id IS DISTINCT FROM OLD.store_id) AND NEW.revision = OLD.revision THEN
        NEW.revision := OLD.revision + 1;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER sales_revision_bump BEFORE UPDATE ON sales
    FOR EACH ROW EXECUTE FUNCTION sales_revision_bump();

CREATE FUNCTION sales_invalidate_discounts() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.revision <> OLD.revision THEN
        UPDATE discount_requests SET status = 'INVALIDATED'
         WHERE sale_id = NEW.id AND status IN ('PENDING', 'APPROVED') AND sale_revision <> NEW.revision;
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER sales_invalidate_discounts AFTER UPDATE OF revision ON sales
    FOR EACH ROW EXECUTE FUNCTION sales_invalidate_discounts();

CREATE FUNCTION sale_items_proforma_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    quoted numeric(18,3);
    used   numeric(18,3);
BEGIN
    IF NEW.proforma_item_id IS NULL THEN
        RETURN NEW;
    END IF;
    SELECT pi.qty INTO quoted
      FROM proforma_items pi
      JOIN proformas p ON p.id = pi.proforma_id
      JOIN sales s ON s.id = NEW.sale_id
     WHERE pi.id = NEW.proforma_item_id
       AND pi.product_id = NEW.product_id
       AND p.customer_id = s.customer_id
       AND p.cancelled_at IS NULL
       AND p.valid_until > now()
       FOR UPDATE OF pi;
    IF quoted IS NULL THEN
        RAISE EXCEPTION 'proforma line does not match customer/product or is no longer valid'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'proforma_mismatch';
    END IF;
    SELECT coalesce(sum(si.qty), 0) INTO used
      FROM sale_items si JOIN sales s ON s.id = si.sale_id
     WHERE si.proforma_item_id = NEW.proforma_item_id AND s.status = 'POSTED' AND si.id <> NEW.id;
    IF used + NEW.qty > quoted THEN
        RAISE EXCEPTION 'quantity exceeds what remains on the proforma line'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'proforma_exceeded';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER sale_items_proforma_guard BEFORE INSERT OR UPDATE ON sale_items
    FOR EACH ROW EXECUTE FUNCTION sale_items_proforma_guard();

CREATE FUNCTION discount_requests_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    s record;
BEGIN
    SELECT store_id, status, revision INTO s FROM sales WHERE id = NEW.sale_id;
    IF TG_OP = 'INSERT' THEN
        IF s.status <> 'DRAFT' OR NEW.sale_revision <> s.revision THEN
            RAISE EXCEPTION 'discounts are requested against the current draft revision'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'discount_revision';
        END IF;
        PERFORM assert_store_operator(NEW.requested_by, s.store_id, 'discount requester');
    END IF;
    IF NEW.status IN ('APPROVED', 'REJECTED') THEN
        PERFORM assert_role(NEW.decided_by, ARRAY['ADMIN']::user_role[], 'discount approver');
        IF TG_OP = 'UPDATE' AND OLD.status <> 'PENDING' THEN
            RAISE EXCEPTION 'only pending discount requests can be decided'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'discount_state';
        END IF;
        IF NEW.status = 'APPROVED' AND NEW.sale_revision <> s.revision THEN
            RAISE EXCEPTION 'the sale changed since the request'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'discount_revision';
        END IF;
    END IF;
    IF TG_OP = 'UPDATE' AND (to_jsonb(NEW) - 'status' - 'decided_by' - 'decided_at')
                            <> (to_jsonb(OLD) - 'status' - 'decided_by' - 'decided_at') THEN
        RAISE EXCEPTION 'discount request contents are immutable'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER discount_requests_guard BEFORE INSERT OR UPDATE ON discount_requests
    FOR EACH ROW EXECUTE FUNCTION discount_requests_guard();
CREATE TRIGGER discount_requests_no_delete BEFORE DELETE ON discount_requests
    FOR EACH ROW EXECUTE FUNCTION reject_change();

CREATE FUNCTION sale_reversals_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.reversed_by, ARRAY['ADMIN']::user_role[], 'sale reverser');
    IF NOT EXISTS (SELECT 1 FROM sales WHERE id = NEW.sale_id AND status = 'POSTED') THEN
        RAISE EXCEPTION 'only posted sales can be reversed'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_state';
    END IF;
    IF EXISTS (SELECT 1 FROM payment_allocations a JOIN payments p ON p.id = a.payment_id
                WHERE a.sale_id = NEW.sale_id AND p.status = 'POSTED') THEN
        RAISE EXCEPTION 'reverse the payments on this invoice first'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_has_payments';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER sale_reversals_guard BEFORE INSERT ON sale_reversals
    FOR EACH ROW EXECUTE FUNCTION sale_reversals_guard();

-- Payments ------------------------------------------------------------------

CREATE FUNCTION payments_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM assert_store_operator(NEW.recorded_by, NEW.store_id, 'payment recorder');
        PERFORM assert_trading_store(NEW.store_id, 'payments');
        IF NEW.status <> 'POSTED' THEN
            RAISE EXCEPTION 'payments are created posted'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'payment_state';
        END IF;
        RETURN NEW;
    END IF;
    IF NOT (OLD.status = 'POSTED' AND NEW.status = 'REVERSED')
       OR (to_jsonb(NEW) - 'status') <> (to_jsonb(OLD) - 'status') THEN
        RAISE EXCEPTION 'payments can only be reversed'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM payment_reversals WHERE payment_id = NEW.id) THEN
        RAISE EXCEPTION 'a payment reversal record is required'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_required';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER payments_guard BEFORE INSERT OR UPDATE ON payments
    FOR EACH ROW EXECUTE FUNCTION payments_guard();

CREATE FUNCTION payment_allocations_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    pay record;
    sale record;
    allocated numeric(18,2);
BEGIN
    SELECT customer_id, status INTO pay FROM payments WHERE id = NEW.payment_id;
    SELECT customer_id, status, total INTO sale FROM sales WHERE id = NEW.sale_id FOR UPDATE;
    IF pay.status <> 'POSTED' OR sale.status <> 'POSTED' THEN
        RAISE EXCEPTION 'allocations need a posted payment and a posted invoice'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'allocation_state';
    END IF;
    IF pay.customer_id <> sale.customer_id THEN
        RAISE EXCEPTION 'payment and invoice belong to different customers'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'allocation_customer';
    END IF;
    SELECT coalesce(sum(a.amount), 0) INTO allocated
      FROM payment_allocations a JOIN payments p ON p.id = a.payment_id
     WHERE a.sale_id = NEW.sale_id AND p.status = 'POSTED';
    IF allocated + NEW.amount > sale.total THEN
        RAISE EXCEPTION 'allocation exceeds the invoice balance'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'allocation_overpay';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER payment_allocations_guard BEFORE INSERT ON payment_allocations
    FOR EACH ROW EXECUTE FUNCTION payment_allocations_guard();

-- At commit, a posted payment must be fully allocated.
CREATE FUNCTION payments_fully_allocated() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    pid uuid;
    amt numeric(18,2);
    st payment_status;
    alloc numeric(18,2);
BEGIN
    IF TG_TABLE_NAME = 'payments' THEN
        pid := NEW.id;
    ELSE
        pid := NEW.payment_id;
    END IF;
    SELECT amount, status INTO amt, st FROM payments WHERE id = pid;
    IF st <> 'POSTED' THEN
        RETURN NULL;
    END IF;
    SELECT coalesce(sum(amount), 0) INTO alloc FROM payment_allocations WHERE payment_id = pid;
    IF alloc <> amt THEN
        RAISE EXCEPTION 'payment % must be fully allocated (% of %)', pid, alloc, amt
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'allocation_sum';
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER payments_fully_allocated AFTER INSERT ON payments
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payments_fully_allocated();
CREATE CONSTRAINT TRIGGER payment_allocations_fully_allocated AFTER INSERT ON payment_allocations
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payments_fully_allocated();

CREATE FUNCTION payment_reversals_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.reversed_by, ARRAY['ADMIN']::user_role[], 'payment reverser');
    IF NOT EXISTS (SELECT 1 FROM payments WHERE id = NEW.payment_id AND status = 'POSTED') THEN
        RAISE EXCEPTION 'only posted payments can be reversed'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_state';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER payment_reversals_guard BEFORE INSERT ON payment_reversals
    FOR EACH ROW EXECUTE FUNCTION payment_reversals_guard();

-- Expenses ------------------------------------------------------------------

CREATE FUNCTION expenses_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM assert_store_operator(NEW.recorded_by, NEW.store_id, 'expense recorder');
        PERFORM assert_trading_store(NEW.store_id, 'expenses');
        IF NEW.status <> 'POSTED' THEN
            RAISE EXCEPTION 'expenses are created posted'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'expense_state';
        END IF;
        RETURN NEW;
    END IF;
    PERFORM assert_role(NEW.voided_by, ARRAY['ADMIN']::user_role[], 'expense voider');
    IF NOT (OLD.status = 'POSTED' AND NEW.status = 'VOIDED')
       OR (to_jsonb(NEW) - 'status' - 'voided_by' - 'voided_at' - 'void_reason')
          <> (to_jsonb(OLD) - 'status' - 'voided_by' - 'voided_at' - 'void_reason') THEN
        RAISE EXCEPTION 'expenses can only be voided'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER expenses_guard BEFORE INSERT OR UPDATE ON expenses
    FOR EACH ROW EXECUTE FUNCTION expenses_guard();
