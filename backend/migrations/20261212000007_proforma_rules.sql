-- Proforma cancellation: only the person who issued it or an admin, and only while no sale
-- (draft or posted) has drawn on any of its lines.
CREATE OR REPLACE FUNCTION proformas_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM assert_role(NEW.issued_by, ARRAY['ADMIN', 'MARKETER', 'STORE_MANAGER']::user_role[], 'proforma issuer');
    IF TG_OP = 'UPDATE' THEN
        IF OLD.cancelled_at IS NOT NULL
           OR (to_jsonb(NEW) - 'cancelled_at' - 'cancelled_by') <> (to_jsonb(OLD) - 'cancelled_at' - 'cancelled_by') THEN
            RAISE EXCEPTION 'proformas can only be cancelled, once'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
        END IF;
        IF NEW.cancelled_by IS DISTINCT FROM NEW.issued_by THEN
            PERFORM assert_role(NEW.cancelled_by, ARRAY['ADMIN']::user_role[], 'proforma canceller');
        END IF;
        IF EXISTS (SELECT 1 FROM sale_items si
                     JOIN proforma_items pi ON pi.id = si.proforma_item_id
                     JOIN sales s ON s.id = si.sale_id
                    WHERE pi.proforma_id = NEW.id AND s.status <> 'REVERSED') THEN
            RAISE EXCEPTION 'a proforma with converted lines cannot be cancelled'
                USING ERRCODE = 'integrity_constraint_violation', HINT = 'proforma_converted';
        END IF;
    END IF;
    RETURN NEW;
END $$;

-- A proforma line snapshots a price row of the same product at that row's price.
CREATE FUNCTION proforma_items_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM product_prices pp
                    WHERE pp.id = NEW.price_id AND pp.product_id = NEW.product_id
                      AND pp.price = NEW.unit_price) THEN
        RAISE EXCEPTION 'proforma line price does not match the product price'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'price_mismatch';
    END IF;
    IF EXISTS (SELECT 1 FROM proformas WHERE id = NEW.proforma_id AND cancelled_at IS NOT NULL) THEN
        RAISE EXCEPTION 'cannot add lines to a cancelled proforma'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'posted_immutable';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER proforma_items_guard BEFORE INSERT ON proforma_items
    FOR EACH ROW EXECUTE FUNCTION proforma_items_guard();
