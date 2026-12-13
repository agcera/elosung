-- Identity & access ---------------------------------------------------------

CREATE TABLE stores (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    code        text NOT NULL CHECK (code ~ '^[A-Z0-9-]{2,16}$'),
    name        text NOT NULL CHECK (length(trim(name)) > 0),
    location    text NOT NULL,
    phone       text,
    store_type  store_type NOT NULL,
    is_active   boolean NOT NULL DEFAULT true,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT stores_code_key UNIQUE (code)
);
CREATE UNIQUE INDEX stores_single_main ON stores (store_type) WHERE store_type = 'MAIN';

CREATE TABLE users (
    id                 uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    role               user_role NOT NULL,
    store_id           uuid REFERENCES stores (id) ON DELETE RESTRICT,
    full_name          text NOT NULL CHECK (length(trim(full_name)) > 0),
    email              text CHECK (email IS NULL OR email ~ '^[^@\s]+@[^@\s]+\.[^@\s]+$'),
    username           text CHECK (username IS NULL OR username ~ '^[a-z0-9._-]{3,32}$'),
    phone              text,
    password_hash      text,
    login_enabled      boolean NOT NULL DEFAULT false,
    email_verified_at  timestamptz,
    preferred_language app_language NOT NULL DEFAULT 'en',
    is_active          boolean NOT NULL DEFAULT true,
    last_login_at      timestamptz,
    created_by         uuid REFERENCES users (id) ON DELETE RESTRICT,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT users_manager_has_store CHECK ((role = 'STORE_MANAGER') = (store_id IS NOT NULL)),
    CONSTRAINT users_login_requires_password CHECK (NOT login_enabled OR password_hash IS NOT NULL),
    CONSTRAINT users_customer_login_requires_verified_email
        CHECK (NOT login_enabled OR role <> 'CUSTOMER' OR (email IS NOT NULL AND email_verified_at IS NOT NULL)),
    CONSTRAINT users_has_login_identifier CHECK (NOT login_enabled OR email IS NOT NULL OR username IS NOT NULL)
);
CREATE UNIQUE INDEX users_email_key ON users (lower(email)) WHERE email IS NOT NULL;
CREATE UNIQUE INDEX users_username_key ON users (lower(username)) WHERE username IS NOT NULL;
CREATE INDEX users_store_idx ON users (store_id);
CREATE INDEX users_role_idx ON users (role);

CREATE TABLE auth_sessions (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id             uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    family_id           uuid NOT NULL,
    refresh_token_hash  text NOT NULL,
    expires_at          timestamptz NOT NULL,
    revoked_at          timestamptz,
    replaced_by         uuid REFERENCES auth_sessions (id) ON DELETE RESTRICT,
    user_agent          text,
    ip_address          inet,
    created_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT auth_sessions_token_key UNIQUE (refresh_token_hash),
    CONSTRAINT auth_sessions_expiry_after_creation CHECK (expires_at > created_at)
);
CREATE INDEX auth_sessions_user_idx ON auth_sessions (user_id);
CREATE INDEX auth_sessions_family_idx ON auth_sessions (family_id);

CREATE TABLE auth_tokens (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    purpose     auth_token_purpose NOT NULL,
    token_hash  text NOT NULL,
    expires_at  timestamptz NOT NULL,
    used_at     timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT auth_tokens_token_key UNIQUE (token_hash),
    CONSTRAINT auth_tokens_expiry_after_creation CHECK (expires_at > created_at)
);
CREATE INDEX auth_tokens_user_idx ON auth_tokens (user_id, purpose);

CREATE TABLE idempotency_keys (
    user_id        uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    key            text NOT NULL CHECK (length(key) BETWEEN 8 AND 128),
    endpoint       text NOT NULL,
    request_hash   text NOT NULL,
    response_code  smallint,
    response_body  jsonb,
    created_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, key)
);

-- Catalogue -----------------------------------------------------------------

CREATE TABLE categories (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name_en     text NOT NULL CHECK (length(trim(name_en)) > 0),
    name_rw     text NOT NULL CHECK (length(trim(name_rw)) > 0),
    description text,
    is_active   boolean NOT NULL DEFAULT true,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX categories_name_en_key ON categories (lower(name_en));
CREATE UNIQUE INDEX categories_name_rw_key ON categories (lower(name_rw));

CREATE TABLE products (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    category_id     uuid NOT NULL REFERENCES categories (id) ON DELETE RESTRICT,
    sku             text NOT NULL CHECK (length(trim(sku)) > 0),
    barcode         text,
    name_en         text NOT NULL CHECK (length(trim(name_en)) > 0),
    name_rw         text NOT NULL CHECK (length(trim(name_rw)) > 0),
    description     text,
    brand           text,
    unit            text NOT NULL CHECK (length(trim(unit)) > 0),
    image_key       text,
    min_stock       numeric(18,3) NOT NULL DEFAULT 0 CHECK (min_stock >= 0),
    is_active       boolean NOT NULL DEFAULT true,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX products_sku_key ON products (upper(sku));
CREATE UNIQUE INDEX products_barcode_key ON products (barcode) WHERE barcode IS NOT NULL;
CREATE INDEX products_category_idx ON products (category_id);

CREATE TABLE product_prices (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id  uuid NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
    price       numeric(18,2) NOT NULL CHECK (price > 0),
    valid_from  timestamptz NOT NULL,
    valid_to    timestamptz,
    set_by      uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT product_prices_valid_range CHECK (valid_to IS NULL OR valid_to > valid_from),
    CONSTRAINT product_prices_no_overlap EXCLUDE USING gist (
        product_id WITH =,
        tstzrange(valid_from, valid_to, '[)') WITH &&
    )
);

-- Parties -------------------------------------------------------------------

CREATE TABLE customers (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    full_name      text NOT NULL CHECK (length(trim(full_name)) > 0),
    company_name   text,
    phone          text NOT NULL CHECK (length(trim(phone)) > 0),
    tin            text,
    location       text,
    email          text CHECK (email IS NULL OR email ~ '^[^@\s]+@[^@\s]+\.[^@\s]+$'),
    user_id        uuid REFERENCES users (id) ON DELETE RESTRICT,
    registered_by  uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    is_active      boolean NOT NULL DEFAULT true,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT customers_user_key UNIQUE (user_id)
);
CREATE UNIQUE INDEX customers_tin_key ON customers (tin) WHERE tin IS NOT NULL;
CREATE INDEX customers_phone_idx ON customers (phone);
CREATE INDEX customers_name_idx ON customers (lower(full_name));
CREATE INDEX customers_company_idx ON customers (lower(company_name));

CREATE TABLE suppliers (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    company_name    text NOT NULL CHECK (length(trim(company_name)) > 0),
    contact_person  text NOT NULL,
    phone           text NOT NULL,
    email           text,
    tin             text,
    location        text,
    is_active       boolean NOT NULL DEFAULT true,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX suppliers_tin_key ON suppliers (tin) WHERE tin IS NOT NULL;

-- Procurement & stock -------------------------------------------------------

CREATE TABLE purchases (
    id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number               text,
    supplier_id          uuid NOT NULL REFERENCES suppliers (id) ON DELETE RESTRICT,
    supplier_invoice_no  text,
    purchase_date        date NOT NULL,
    arrival_date         date NOT NULL,
    store_id             uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    status               purchase_status NOT NULL DEFAULT 'DRAFT',
    notes                text,
    created_by           uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    posted_by            uuid REFERENCES users (id) ON DELETE RESTRICT,
    posted_at            timestamptz,
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT purchases_number_key UNIQUE (number),
    CONSTRAINT purchases_arrival_after_purchase CHECK (arrival_date >= purchase_date),
    CONSTRAINT purchases_posted_fields CHECK (
        (status = 'DRAFT') = (posted_at IS NULL AND posted_by IS NULL AND number IS NULL)
    )
);
CREATE INDEX purchases_supplier_idx ON purchases (supplier_id);
CREATE INDEX purchases_date_idx ON purchases (purchase_date);

CREATE TABLE batches (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    purchase_id       uuid NOT NULL REFERENCES purchases (id) ON DELETE RESTRICT,
    product_id        uuid NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
    batch_no          text NOT NULL,
    qty_received      numeric(18,3) NOT NULL CHECK (qty_received > 0),
    unit_cost         numeric(20,6) NOT NULL CHECK (unit_cost >= 0),
    extra_cost        numeric(18,2) NOT NULL DEFAULT 0 CHECK (extra_cost >= 0),
    landed_unit_cost  numeric(20,6) GENERATED ALWAYS AS (unit_cost + extra_cost / qty_received) STORED,
    created_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT batches_batch_no_key UNIQUE (batch_no)
);
CREATE INDEX batches_purchase_idx ON batches (purchase_id);
CREATE INDEX batches_product_idx ON batches (product_id);

CREATE TABLE store_stock (
    store_id    uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    batch_id    uuid NOT NULL REFERENCES batches (id) ON DELETE RESTRICT,
    quantity    numeric(18,3) NOT NULL CHECK (quantity >= 0),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (store_id, batch_id)
);
CREATE INDEX store_stock_batch_idx ON store_stock (batch_id);

CREATE TABLE transfers (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number         text NOT NULL,
    from_store_id  uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    to_store_id    uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    status         transfer_status NOT NULL DEFAULT 'POSTED',
    notes          text,
    created_by     uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    posted_at      timestamptz NOT NULL DEFAULT now(),
    reversed_by    uuid REFERENCES users (id) ON DELETE RESTRICT,
    reversed_at    timestamptz,
    reversal_reason text,
    CONSTRAINT transfers_number_key UNIQUE (number),
    CONSTRAINT transfers_distinct_stores CHECK (from_store_id <> to_store_id),
    CONSTRAINT transfers_reversal_fields CHECK (
        (status = 'REVERSED') = (reversed_by IS NOT NULL AND reversed_at IS NOT NULL
                                 AND reversal_reason IS NOT NULL AND length(trim(reversal_reason)) > 0)
    )
);
CREATE INDEX transfers_from_idx ON transfers (from_store_id);
CREATE INDEX transfers_to_idx ON transfers (to_store_id);
CREATE INDEX transfers_posted_idx ON transfers (posted_at);

CREATE TABLE transfer_items (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_id  uuid NOT NULL REFERENCES transfers (id) ON DELETE RESTRICT,
    batch_id     uuid NOT NULL REFERENCES batches (id) ON DELETE RESTRICT,
    qty          numeric(18,3) NOT NULL CHECK (qty > 0),
    CONSTRAINT transfer_items_unique_batch UNIQUE (transfer_id, batch_id)
);
CREATE INDEX transfer_items_batch_idx ON transfer_items (batch_id);

CREATE TABLE stock_movements (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    store_id       uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    batch_id       uuid NOT NULL REFERENCES batches (id) ON DELETE RESTRICT,
    movement_type  movement_type NOT NULL,
    qty_change     numeric(18,3) NOT NULL CHECK (qty_change <> 0),
    balance_after  numeric(18,3) NOT NULL CHECK (balance_after >= 0),
    ref_type       movement_ref NOT NULL,
    ref_id         uuid NOT NULL,
    actor_id       uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    reason         text,
    created_at     timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT stock_movements_adjustment_reason CHECK (
        movement_type <> 'ADJUSTMENT' OR (reason IS NOT NULL AND length(trim(reason)) > 0)
    ),
    CONSTRAINT stock_movements_sign CHECK (
        CASE movement_type
            WHEN 'RECEIPT'       THEN qty_change > 0
            WHEN 'TRANSFER_IN'   THEN qty_change > 0
            WHEN 'SALE_REVERSAL' THEN qty_change > 0
            WHEN 'RECEIPT_REVERSAL' THEN qty_change < 0
            WHEN 'TRANSFER_OUT'  THEN qty_change < 0
            WHEN 'SALE'          THEN qty_change < 0
            ELSE true
        END
    ),
    CONSTRAINT stock_movements_ref_matches_type CHECK (
        CASE movement_type
            WHEN 'RECEIPT' THEN ref_type = 'PURCHASE'
            WHEN 'RECEIPT_REVERSAL' THEN ref_type = 'PURCHASE'
            WHEN 'TRANSFER_OUT' THEN ref_type = 'TRANSFER'
            WHEN 'TRANSFER_IN' THEN ref_type = 'TRANSFER'
            WHEN 'TRANSFER_REVERSAL' THEN ref_type = 'TRANSFER'
            WHEN 'SALE' THEN ref_type = 'SALE'
            WHEN 'SALE_REVERSAL' THEN ref_type = 'SALE'
            WHEN 'ADJUSTMENT' THEN ref_type = 'ADJUSTMENT'
        END
    )
);
CREATE INDEX stock_movements_store_batch_idx ON stock_movements (store_id, batch_id);
CREATE INDEX stock_movements_ref_idx ON stock_movements (ref_type, ref_id);
CREATE INDEX stock_movements_created_idx ON stock_movements (created_at);

-- Quotes --------------------------------------------------------------------

CREATE TABLE proformas (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number        text NOT NULL,
    customer_id   uuid NOT NULL REFERENCES customers (id) ON DELETE RESTRICT,
    marketer_id   uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    language      app_language NOT NULL DEFAULT 'en',
    issued_at     timestamptz NOT NULL DEFAULT now(),
    valid_until   timestamptz NOT NULL,
    cancelled_at  timestamptz,
    cancelled_by  uuid REFERENCES users (id) ON DELETE RESTRICT,
    notes         text,
    CONSTRAINT proformas_number_key UNIQUE (number),
    CONSTRAINT proformas_validity CHECK (valid_until > issued_at),
    CONSTRAINT proformas_cancel_fields CHECK ((cancelled_at IS NULL) = (cancelled_by IS NULL))
);
CREATE INDEX proformas_customer_idx ON proformas (customer_id);
CREATE INDEX proformas_marketer_idx ON proformas (marketer_id);
CREATE INDEX proformas_issued_idx ON proformas (issued_at);

CREATE TABLE proforma_items (
    id                      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    proforma_id             uuid NOT NULL REFERENCES proformas (id) ON DELETE RESTRICT,
    product_id              uuid NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
    price_id                uuid NOT NULL REFERENCES product_prices (id) ON DELETE RESTRICT,
    qty                     numeric(18,3) NOT NULL CHECK (qty > 0),
    unit_price              numeric(18,2) NOT NULL CHECK (unit_price > 0),
    line_total              numeric(18,2) NOT NULL,
    available_qty_at_issue  numeric(18,3) NOT NULL CHECK (available_qty_at_issue >= 0),
    CONSTRAINT proforma_items_unique_product UNIQUE (proforma_id, product_id),
    CONSTRAINT proforma_items_total CHECK (line_total = round(qty * unit_price, 2))
);
CREATE INDEX proforma_items_product_idx ON proforma_items (product_id);

-- Sales ---------------------------------------------------------------------

CREATE TABLE sales (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number            text,
    customer_id       uuid NOT NULL REFERENCES customers (id) ON DELETE RESTRICT,
    store_id          uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    sold_by           uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    status            sale_status NOT NULL DEFAULT 'DRAFT',
    revision          integer NOT NULL DEFAULT 1 CHECK (revision > 0),
    subtotal          numeric(18,2) NOT NULL DEFAULT 0 CHECK (subtotal >= 0),
    discount_percent  numeric(5,2) NOT NULL DEFAULT 0 CHECK (discount_percent >= 0 AND discount_percent <= 100),
    discount_amount   numeric(18,2) NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    total             numeric(18,2) NOT NULL DEFAULT 0 CHECK (total >= 0),
    notes             text,
    posted_at         timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT sales_number_key UNIQUE (number),
    CONSTRAINT sales_totals CHECK (total = subtotal - discount_amount AND discount_amount <= subtotal),
    CONSTRAINT sales_posted_fields CHECK ((status = 'DRAFT') = (number IS NULL AND posted_at IS NULL))
);
CREATE INDEX sales_customer_idx ON sales (customer_id);
CREATE INDEX sales_store_idx ON sales (store_id);
CREATE INDEX sales_posted_idx ON sales (posted_at);
CREATE INDEX sales_status_idx ON sales (status);

CREATE TABLE sale_items (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id           uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    product_id        uuid NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
    price_id          uuid NOT NULL REFERENCES product_prices (id) ON DELETE RESTRICT,
    proforma_item_id  uuid REFERENCES proforma_items (id) ON DELETE RESTRICT,
    qty               numeric(18,3) NOT NULL CHECK (qty > 0),
    unit_price        numeric(18,2) NOT NULL CHECK (unit_price > 0),
    discount_amount   numeric(18,2) NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    line_total        numeric(18,2) NOT NULL,
    CONSTRAINT sale_items_total CHECK (line_total = round(qty * unit_price, 2) - discount_amount),
    CONSTRAINT sale_items_discount_le_gross CHECK (discount_amount <= round(qty * unit_price, 2))
);
CREATE INDEX sale_items_sale_idx ON sale_items (sale_id);
CREATE INDEX sale_items_product_idx ON sale_items (product_id);
CREATE INDEX sale_items_proforma_item_idx ON sale_items (proforma_item_id);

CREATE TABLE sale_item_batches (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_item_id        uuid NOT NULL REFERENCES sale_items (id) ON DELETE CASCADE,
    batch_id            uuid NOT NULL REFERENCES batches (id) ON DELETE RESTRICT,
    qty                 numeric(18,3) NOT NULL CHECK (qty > 0),
    unit_cost_snapshot  numeric(20,6) NOT NULL CHECK (unit_cost_snapshot >= 0),
    net_revenue         numeric(18,2) NOT NULL CHECK (net_revenue >= 0),
    CONSTRAINT sale_item_batches_unique UNIQUE (sale_item_id, batch_id)
);
CREATE INDEX sale_item_batches_batch_idx ON sale_item_batches (batch_id);

CREATE TABLE discount_requests (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id        uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    sale_revision  integer NOT NULL,
    percent        numeric(5,2) NOT NULL CHECK (percent > 0 AND percent <= 100),
    reason         text NOT NULL CHECK (length(trim(reason)) > 0),
    status         discount_status NOT NULL DEFAULT 'PENDING',
    requested_by   uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    requested_at   timestamptz NOT NULL DEFAULT now(),
    decided_by     uuid REFERENCES users (id) ON DELETE RESTRICT,
    decided_at     timestamptz,
    CONSTRAINT discount_requests_decision_fields CHECK (
        (status IN ('APPROVED', 'REJECTED')) = (decided_by IS NOT NULL AND decided_at IS NOT NULL)
        OR status = 'INVALIDATED'
    )
);
CREATE UNIQUE INDEX discount_requests_one_approved ON discount_requests (sale_id) WHERE status = 'APPROVED';
CREATE UNIQUE INDEX discount_requests_one_pending ON discount_requests (sale_id) WHERE status = 'PENDING';
CREATE INDEX discount_requests_status_idx ON discount_requests (status);

CREATE TABLE sale_reversals (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id      uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    reason       text NOT NULL CHECK (length(trim(reason)) > 0),
    reversed_by  uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    reversed_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT sale_reversals_sale_key UNIQUE (sale_id)
);

-- Payments ------------------------------------------------------------------

CREATE TABLE payments (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number        text NOT NULL,
    customer_id   uuid NOT NULL REFERENCES customers (id) ON DELETE RESTRICT,
    store_id      uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    amount        numeric(18,2) NOT NULL CHECK (amount > 0),
    method        payment_method NOT NULL,
    external_ref  text,
    paid_at       timestamptz NOT NULL,
    status        payment_status NOT NULL DEFAULT 'POSTED',
    notes         text,
    recorded_by   uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    created_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT payments_number_key UNIQUE (number)
);
CREATE INDEX payments_customer_idx ON payments (customer_id);
CREATE INDEX payments_store_idx ON payments (store_id);
CREATE INDEX payments_paid_idx ON payments (paid_at);

CREATE TABLE payment_allocations (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_id  uuid NOT NULL REFERENCES payments (id) ON DELETE RESTRICT,
    sale_id     uuid NOT NULL REFERENCES sales (id) ON DELETE RESTRICT,
    amount      numeric(18,2) NOT NULL CHECK (amount > 0),
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT payment_allocations_unique UNIQUE (payment_id, sale_id)
);
CREATE INDEX payment_allocations_sale_idx ON payment_allocations (sale_id);

CREATE TABLE payment_reversals (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_id   uuid NOT NULL REFERENCES payments (id) ON DELETE RESTRICT,
    reason       text NOT NULL CHECK (length(trim(reason)) > 0),
    reversed_by  uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    reversed_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT payment_reversals_payment_key UNIQUE (payment_id)
);

-- Expenses ------------------------------------------------------------------

CREATE TABLE expense_categories (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name_en     text NOT NULL CHECK (length(trim(name_en)) > 0),
    name_rw     text NOT NULL CHECK (length(trim(name_rw)) > 0),
    is_active   boolean NOT NULL DEFAULT true,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX expense_categories_name_en_key ON expense_categories (lower(name_en));

CREATE TABLE expenses (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number        text NOT NULL,
    store_id      uuid NOT NULL REFERENCES stores (id) ON DELETE RESTRICT,
    category_id   uuid NOT NULL REFERENCES expense_categories (id) ON DELETE RESTRICT,
    amount        numeric(18,2) NOT NULL CHECK (amount > 0),
    expense_date  date NOT NULL,
    description   text NOT NULL CHECK (length(trim(description)) > 0),
    receipt_key   text,
    status        expense_status NOT NULL DEFAULT 'POSTED',
    recorded_by   uuid NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    created_at    timestamptz NOT NULL DEFAULT now(),
    voided_by     uuid REFERENCES users (id) ON DELETE RESTRICT,
    voided_at     timestamptz,
    void_reason   text,
    CONSTRAINT expenses_number_key UNIQUE (number),
    CONSTRAINT expenses_void_fields CHECK (
        (status = 'VOIDED') = (voided_by IS NOT NULL AND voided_at IS NOT NULL
                               AND void_reason IS NOT NULL AND length(trim(void_reason)) > 0)
    )
);
CREATE INDEX expenses_store_idx ON expenses (store_id);
CREATE INDEX expenses_date_idx ON expenses (expense_date);
CREATE INDEX expenses_category_idx ON expenses (category_id);

-- System --------------------------------------------------------------------

CREATE TABLE document_sequences (
    prefix      text NOT NULL CHECK (prefix IN ('INV', 'PRO', 'PAY', 'TRF', 'PUR', 'EXP')),
    year        integer NOT NULL CHECK (year BETWEEN 2000 AND 9999),
    last_value  integer NOT NULL CHECK (last_value >= 0),
    PRIMARY KEY (prefix, year)
);

CREATE TABLE settings (
    key         text PRIMARY KEY CHECK (key ~ '^[a-z0-9_.]+$'),
    value       jsonb NOT NULL,
    updated_by  uuid REFERENCES users (id) ON DELETE RESTRICT,
    updated_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE audit_log (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    occurred_at  timestamptz NOT NULL DEFAULT clock_timestamp(),
    actor_id     uuid,
    db_user      text NOT NULL DEFAULT current_user,
    action       text NOT NULL CHECK (action IN ('INSERT', 'UPDATE', 'DELETE')),
    table_name   text NOT NULL,
    row_id       text,
    old_values   jsonb,
    new_values   jsonb,
    ip_address   inet,
    request_id   text
);
CREATE INDEX audit_log_table_row_idx ON audit_log (table_name, row_id);
CREATE INDEX audit_log_actor_idx ON audit_log (actor_id);
CREATE INDEX audit_log_occurred_idx ON audit_log (occurred_at);
