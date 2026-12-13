-- Uploaded files and issued PDFs live in object storage; these tables hold only their metadata.

-- Product images: bytes move to storage. Images stored in the database before this migration
-- cannot be carried over by SQL and are removed; products show no image until re-uploaded.
UPDATE products SET image_key = NULL WHERE image_key IS NOT NULL;
DELETE FROM product_images;
ALTER TABLE product_images
    DROP COLUMN bytes,
    ADD COLUMN object_key text NOT NULL CONSTRAINT product_images_object_key_format
        CHECK (object_key ~ '^products/[0-9a-f-]{36}/[0-9a-f]{64}$'),
    ADD COLUMN size_bytes integer NOT NULL CONSTRAINT product_images_size
        CHECK (size_bytes BETWEEN 1 AND 2097152);

-- Attachments ---------------------------------------------------------------------------------

CREATE TABLE attachments (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    purchase_id   uuid REFERENCES purchases (id) ON DELETE RESTRICT,
    transfer_id   uuid REFERENCES transfers (id) ON DELETE RESTRICT,
    sale_id       uuid REFERENCES sales (id) ON DELETE RESTRICT,
    payment_id    uuid REFERENCES payments (id) ON DELETE RESTRICT,
    expense_id    uuid REFERENCES expenses (id) ON DELETE RESTRICT,
    file_name     text NOT NULL CONSTRAINT attachments_file_name
        CHECK (length(file_name) BETWEEN 1 AND 200 AND file_name !~ '[/\\[:cntrl:]]'),
    content_type  text NOT NULL CONSTRAINT attachments_content_type
        CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes    integer NOT NULL CONSTRAINT attachments_size CHECK (size_bytes BETWEEN 1 AND 10485760),
    sha256        text NOT NULL CONSTRAINT attachments_sha256 CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    object_key    text NOT NULL UNIQUE CONSTRAINT attachments_object_key_format
        CHECK (object_key ~ '^attachments/[0-9a-f-]{36}$'),
    uploaded_by   uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    uploaded_at   timestamptz NOT NULL DEFAULT now(),
    deleted_by    uuid REFERENCES users (id) ON DELETE RESTRICT,
    deleted_at    timestamptz,
    CONSTRAINT attachments_one_owner
        CHECK (num_nonnulls(purchase_id, transfer_id, sale_id, payment_id, expense_id) = 1),
    CONSTRAINT attachments_deleted_pair CHECK ((deleted_by IS NULL) = (deleted_at IS NULL))
);
CREATE INDEX attachments_purchase ON attachments (purchase_id) WHERE purchase_id IS NOT NULL;
CREATE INDEX attachments_transfer ON attachments (transfer_id) WHERE transfer_id IS NOT NULL;
CREATE INDEX attachments_sale ON attachments (sale_id) WHERE sale_id IS NOT NULL;
CREATE INDEX attachments_payment ON attachments (payment_id) WHERE payment_id IS NOT NULL;
CREATE INDEX attachments_expense ON attachments (expense_id) WHERE expense_id IS NOT NULL;

-- Rows are kept for the record: the only change allowed is marking one deleted, once.
CREATE FUNCTION attachments_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.deleted_at IS NOT NULL
       OR NEW.deleted_at IS NULL
       OR (to_jsonb(NEW) - 'deleted_at' - 'deleted_by') <> (to_jsonb(OLD) - 'deleted_at' - 'deleted_by') THEN
        RAISE EXCEPTION 'an attachment can only be marked deleted, once'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER attachments_update_guard BEFORE UPDATE ON attachments
    FOR EACH ROW EXECUTE FUNCTION attachments_guard();
CREATE TRIGGER attachments_no_delete BEFORE DELETE ON attachments
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER attachments_no_truncate BEFORE TRUNCATE ON attachments
    FOR EACH STATEMENT EXECUTE FUNCTION reject_change();
CREATE TRIGGER attachments_audit AFTER INSERT OR UPDATE OR DELETE ON attachments
    FOR EACH ROW EXECUTE FUNCTION audit_row();

-- Issued PDF archive --------------------------------------------------------------------------

CREATE TABLE document_archives (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id      uuid REFERENCES sales (id) ON DELETE RESTRICT,
    proforma_id  uuid REFERENCES proformas (id) ON DELETE RESTRICT,
    -- Invoices are issued per language; a proforma has one layout.
    language     text CONSTRAINT document_archives_language CHECK (language IN ('en', 'rw')),
    sha256       text NOT NULL CONSTRAINT document_archives_sha256 CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    size_bytes   integer NOT NULL CONSTRAINT document_archives_size CHECK (size_bytes > 0),
    object_key   text NOT NULL UNIQUE CONSTRAINT document_archives_object_key_format
        CHECK (object_key ~ '^archive/(invoice/[0-9a-f-]{36}/(en|rw)|proforma/[0-9a-f-]{36})/[0-9a-f]{64}\.pdf$'),
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT document_archives_one_document CHECK (num_nonnulls(sale_id, proforma_id) = 1),
    CONSTRAINT document_archives_language_for_invoices CHECK ((sale_id IS NULL) = (language IS NULL))
);
CREATE UNIQUE INDEX document_archives_sale_language ON document_archives (sale_id, language)
    WHERE sale_id IS NOT NULL;
CREATE UNIQUE INDEX document_archives_proforma ON document_archives (proforma_id)
    WHERE proforma_id IS NOT NULL;
CREATE TRIGGER document_archives_append_only BEFORE UPDATE OR DELETE ON document_archives
    FOR EACH ROW EXECUTE FUNCTION reject_change();
CREATE TRIGGER document_archives_no_truncate BEFORE TRUNCATE ON document_archives
    FOR EACH STATEMENT EXECUTE FUNCTION reject_change();
CREATE TRIGGER document_archives_audit AFTER INSERT ON document_archives
    FOR EACH ROW EXECUTE FUNCTION audit_row();

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        -- Default privileges would also grant the rest; the API never needs it.
        REVOKE ALL ON attachments, document_archives FROM elosung_app;
        GRANT SELECT, INSERT, UPDATE (deleted_at, deleted_by) ON attachments TO elosung_app;
        GRANT SELECT, INSERT ON document_archives TO elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON attachments, document_archives TO elosung_readonly;
    END IF;
END $$;
