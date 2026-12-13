-- The main store is created by the prod seed; its row stays, only its details change.
CREATE FUNCTION stores_main_locked() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.store_type IS DISTINCT FROM OLD.store_type
        OR (OLD.store_type = 'MAIN' AND (NEW.code IS DISTINCT FROM OLD.code OR NOT NEW.is_active)) THEN
        RAISE EXCEPTION 'the main store type, code and active state cannot change'
            USING ERRCODE = 'integrity_constraint_violation', HINT = 'main_store_locked';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER stores_main_locked
    BEFORE UPDATE ON stores
    FOR EACH ROW EXECUTE FUNCTION stores_main_locked();
