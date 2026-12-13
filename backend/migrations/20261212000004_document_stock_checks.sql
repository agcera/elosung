-- At commit, every stock-moving document must be matched exactly by its ledger rows
-- for its current status. Forward rows are written while the document is DRAFT/new;
-- reversal rows are written after its status becomes REVERSED.

CREATE FUNCTION ledger_qty(p_ref movement_ref, p_id uuid, p_type movement_type, p_store uuid, p_batch uuid)
RETURNS numeric LANGUAGE sql STABLE AS $$
    SELECT coalesce(sum(qty_change), 0) FROM stock_movements
     WHERE ref_type = p_ref AND ref_id = p_id AND movement_type = p_type
       AND store_id = p_store AND batch_id = p_batch
$$;

CREATE FUNCTION assert_document_ledger(p_ref movement_ref, p_id uuid) RETURNS void
LANGUAGE plpgsql STABLE AS $$
DECLARE
    st text;
    bad boolean;
BEGIN
    IF p_ref = 'PURCHASE' THEN
        SELECT status::text INTO st FROM purchases WHERE id = p_id;
        SELECT EXISTS (
            SELECT 1 FROM stock_movements m
             WHERE m.ref_type = 'PURCHASE' AND m.ref_id = p_id
               AND NOT EXISTS (SELECT 1 FROM batches b JOIN purchases p ON p.id = b.purchase_id
                                WHERE b.id = m.batch_id AND p.id = p_id AND m.store_id = p.store_id)
        ) OR EXISTS (
            SELECT 1 FROM batches b JOIN purchases p ON p.id = b.purchase_id
             WHERE p.id = p_id AND (
                 ledger_qty('PURCHASE', p_id, 'RECEIPT', p.store_id, b.id)
                     <> CASE WHEN st = 'DRAFT' THEN 0 ELSE b.qty_received END
              OR ledger_qty('PURCHASE', p_id, 'RECEIPT_REVERSAL', p.store_id, b.id)
                     <> CASE WHEN st = 'REVERSED' THEN -b.qty_received ELSE 0 END)
        ) INTO bad;

    ELSIF p_ref = 'SALE' THEN
        SELECT status::text INTO st FROM sales WHERE id = p_id;
        WITH alloc AS (
            SELECT s.store_id, sb.batch_id, sum(sb.qty) AS qty
              FROM sales s JOIN sale_items si ON si.sale_id = s.id
              JOIN sale_item_batches sb ON sb.sale_item_id = si.id
             WHERE s.id = p_id GROUP BY s.store_id, sb.batch_id
        )
        SELECT EXISTS (
            SELECT 1 FROM stock_movements m
             WHERE m.ref_type = 'SALE' AND m.ref_id = p_id
               AND NOT EXISTS (SELECT 1 FROM alloc a WHERE a.batch_id = m.batch_id AND a.store_id = m.store_id)
        ) OR EXISTS (
            SELECT 1 FROM alloc a WHERE
                 ledger_qty('SALE', p_id, 'SALE', a.store_id, a.batch_id)
                     <> CASE WHEN st = 'DRAFT' THEN 0 ELSE -a.qty END
              OR ledger_qty('SALE', p_id, 'SALE_REVERSAL', a.store_id, a.batch_id)
                     <> CASE WHEN st = 'REVERSED' THEN a.qty ELSE 0 END
        ) OR (st = 'REVERSED' AND NOT EXISTS (SELECT 1 FROM sale_reversals WHERE sale_id = p_id))
        INTO bad;

    ELSIF p_ref = 'TRANSFER' THEN
        SELECT status::text INTO st FROM transfers WHERE id = p_id;
        SELECT NOT EXISTS (SELECT 1 FROM transfer_items WHERE transfer_id = p_id)
        OR EXISTS (
            SELECT 1 FROM transfers t JOIN transfer_items i ON i.transfer_id = t.id
             WHERE t.id = p_id AND (
                 ledger_qty('TRANSFER', p_id, 'TRANSFER_OUT', t.from_store_id, i.batch_id) <> -i.qty
              OR ledger_qty('TRANSFER', p_id, 'TRANSFER_IN', t.to_store_id, i.batch_id) <> i.qty
              OR ledger_qty('TRANSFER', p_id, 'TRANSFER_REVERSAL', t.to_store_id, i.batch_id)
                     <> CASE WHEN st = 'REVERSED' THEN -i.qty ELSE 0 END
              OR ledger_qty('TRANSFER', p_id, 'TRANSFER_REVERSAL', t.from_store_id, i.batch_id)
                     <> CASE WHEN st = 'REVERSED' THEN i.qty ELSE 0 END)
        ) INTO bad;
    ELSE
        RETURN;
    END IF;

    IF bad THEN
        RAISE EXCEPTION '% % stock movements do not match the document', p_ref, p_id
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'stock_mismatch';
    END IF;
END $$;

CREATE FUNCTION check_document_ledger() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    CASE TG_TABLE_NAME
        WHEN 'stock_movements' THEN PERFORM assert_document_ledger(NEW.ref_type, NEW.ref_id);
        WHEN 'purchases' THEN PERFORM assert_document_ledger('PURCHASE', NEW.id);
        WHEN 'sales' THEN PERFORM assert_document_ledger('SALE', NEW.id);
        WHEN 'transfers' THEN PERFORM assert_document_ledger('TRANSFER', NEW.id);
        WHEN 'sale_reversals' THEN
            IF NOT EXISTS (SELECT 1 FROM sales WHERE id = NEW.sale_id AND status = 'REVERSED') THEN
                RAISE EXCEPTION 'sale reversal recorded but the sale was not reversed'
                    USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_incomplete';
            END IF;
        WHEN 'payment_reversals' THEN
            IF NOT EXISTS (SELECT 1 FROM payments WHERE id = NEW.payment_id AND status = 'REVERSED') THEN
                RAISE EXCEPTION 'payment reversal recorded but the payment was not reversed'
                    USING ERRCODE = 'integrity_constraint_violation', HINT = 'reversal_incomplete';
            END IF;
    END CASE;
    RETURN NULL;
END $$;

CREATE CONSTRAINT TRIGGER stock_movements_document_check AFTER INSERT ON stock_movements
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();
CREATE CONSTRAINT TRIGGER purchases_document_check AFTER UPDATE OF status ON purchases
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();
CREATE CONSTRAINT TRIGGER sales_document_check AFTER UPDATE OF status ON sales
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();
CREATE CONSTRAINT TRIGGER transfers_document_check AFTER INSERT OR UPDATE ON transfers
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();
CREATE CONSTRAINT TRIGGER sale_reversals_document_check AFTER INSERT ON sale_reversals
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();
CREATE CONSTRAINT TRIGGER payment_reversals_document_check AFTER INSERT ON payment_reversals
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION check_document_ledger();

-- Purchases must have batches when posted.
CREATE FUNCTION purchases_post_check() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.status = 'DRAFT' AND NEW.status = 'POSTED'
       AND NOT EXISTS (SELECT 1 FROM batches WHERE purchase_id = NEW.id) THEN
        RAISE EXCEPTION 'a purchase needs at least one batch'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'purchase_empty';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER purchases_post_check BEFORE UPDATE OF status ON purchases
    FOR EACH ROW EXECUTE FUNCTION purchases_post_check();
