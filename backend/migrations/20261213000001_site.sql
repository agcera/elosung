-- Product images, public quote requests and website settings.

-- One image per product. products.image_key holds the image's sha256 so URLs change when it does.
-- Not audited row by row (the bytes would be copied into audit_log); the image_key change on products is.
CREATE TABLE product_images (
    product_id    uuid PRIMARY KEY REFERENCES products (id) ON DELETE CASCADE,
    content_type  text NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png', 'image/webp')),
    bytes         bytea NOT NULL CHECK (octet_length(bytes) BETWEEN 1 AND 2097152),
    sha256        text NOT NULL,
    updated_by    uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    updated_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TYPE quote_request_status AS ENUM ('NEW', 'HANDLED');

CREATE TABLE quote_requests (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name         text NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    phone        text NOT NULL CHECK (length(trim(phone)) BETWEEN 5 AND 40),
    email        text CHECK (email IS NULL OR length(email) <= 254),
    company      text CHECK (company IS NULL OR length(company) <= 200),
    message      text CHECK (message IS NULL OR length(message) <= 2000),
    -- [{product_id, name, qty}] as chosen on the website; names are kept as shown then.
    items        jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(items) = 'array' AND jsonb_array_length(items) <= 50),
    status       quote_request_status NOT NULL DEFAULT 'NEW',
    handled_by   uuid REFERENCES users (id) ON DELETE RESTRICT,
    handled_at   timestamptz,
    ip_address   inet,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT quote_requests_handled CHECK ((status = 'HANDLED') = (handled_by IS NOT NULL AND handled_at IS NOT NULL))
);
CREATE INDEX quote_requests_created ON quote_requests (created_at DESC);

CREATE TRIGGER quote_requests_audit AFTER INSERT OR UPDATE OR DELETE ON quote_requests
    FOR EACH ROW EXECUTE FUNCTION audit_row();

-- Placeholder content until the owner supplies the real text; editable under Settings.
INSERT INTO settings (key, value) VALUES
    ('company.phone', '"+250 788 000 000"'),
    ('company.email', '"info@example.com"'),
    ('company.address', '"KN 4 Ave, Kigali, Rwanda"'),
    ('company.hours', '"Mon–Sat, 8:00–18:00"'),
    ('company.tagline_en', '"Quality goods for homes and businesses across Rwanda."'),
    ('company.tagline_rw', '"Ibicuruzwa byiza ku ngo n''ibigo mu Rwanda hose."'),
    ('company.about_en', '"E,Losung Ltd supplies quality products to households, shops and businesses. We keep stock in several stores so you can collect quickly, and our team prepares a quote for any order."'),
    ('company.about_rw', '"E,Losung Ltd itanga ibicuruzwa byiza ku ngo, amaduka n''ibigo. Dufite ububiko mu maduka atandukanye kugira ngo ubone ibyo ukeneye vuba, kandi itsinda ryacu rigutegurira igiciro cy''ibyo ushaka byose."'),
    ('public.show_prices', 'false')
ON CONFLICT (key) DO NOTHING;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_app') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON product_images, quote_requests TO elosung_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'elosung_readonly') THEN
        GRANT SELECT ON product_images, quote_requests TO elosung_readonly;
    END IF;
END $$;
