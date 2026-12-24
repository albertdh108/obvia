-- Sample data of a company database, in the schema of the release the
-- migration job starts from (v0.37.0-beta, docs/ci.md, "Migration"): what
-- a company of that release had (contacts with addresses, VAT rates,
-- products, a service, stock, a worksheet with a task). Made up.

\set u '''0190aaaa-0000-7000-8000-000000000001'''

-- The release copied the user into the company database.
INSERT INTO users (id, email, first_name, last_name, status, locale, email_verified_at)
VALUES (:u, 'mia.claes@example.com', 'Mia', 'Claes', 'active', 'nl-BE', now());

INSERT INTO address (id, type, country_code, postal_code, settlement, name_of_public_space,
                     house_number, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000101', 'full_address', 'BE', '8000', 'Brugge',
        'Markt', '7', :u),
       ('0190aaaa-0000-7000-8000-000000000102', 'full_address', 'BE', '3500', 'Hasselt',
        'Grote Markt', '3', :u),
       ('0190aaaa-0000-7000-8000-000000000103', 'full_address', 'BE', '1000', 'Brussel',
        'Wetstraat', '200', :u);

INSERT INTO owner_profile (id, name, contact_name, email, phone_number, owner_profile_type,
                           billing_address, document_prefix)
VALUES ('0190aaaa-0000-7000-8000-000000000201', 'Klaproos Proef BV', 'Mia Claes',
        'info@klaproos.example', '+3250000000', 'legal',
        '0190aaaa-0000-7000-8000-000000000101', 'KLP');

INSERT INTO customers (id, name, contact_name, email, phone_number, status, customer_type,
                       billing_address, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000301', 'Klant Lelie NV', 'Jan Peeters',
        'boekhouding@lelie.example', '+3211000000', 'active', 'legal',
        '0190aaaa-0000-7000-8000-000000000102', :u),
       ('0190aaaa-0000-7000-8000-000000000302', 'Sofie Wouters', NULL, NULL, NULL, 'active',
        'natural', '0190aaaa-0000-7000-8000-000000000103', :u);

INSERT INTO taxes (id, rate, description, country_code, tax_category, is_rate_applicable,
                   is_default, status, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000401', 21, 'Btw 21%', 'BE', 'S', true, true,
        'active', :u),
       ('0190aaaa-0000-7000-8000-000000000402', 6, 'Btw 6%', 'BE', 'S', true, false,
        'active', :u),
       ('0190aaaa-0000-7000-8000-000000000403', NULL, 'Vrijgesteld', 'BE', 'E', false, false,
        'active', :u);

INSERT INTO units_of_measure (id, unit_of_measure, module, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000501', 'stuk', 'products', :u),
       ('0190aaaa-0000-7000-8000-000000000502', 'uur', 'services', :u);

INSERT INTO products (id, name, description, unit_of_measure_id, status, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000601', 'Fietslamp LED', 'Proefproduct',
        '0190aaaa-0000-7000-8000-000000000501', 'active', :u),
       ('0190aaaa-0000-7000-8000-000000000602', 'Fietsslot', NULL,
        '0190aaaa-0000-7000-8000-000000000501', 'active', :u);

INSERT INTO services (id, name, description, default_price, default_tax_id, currency_code,
                      status, unit_of_measure_id, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000701', 'Herstelling', 'Per uur', 45.00,
        '0190aaaa-0000-7000-8000-000000000401', 'EUR', 'active',
        '0190aaaa-0000-7000-8000-000000000502', :u);

INSERT INTO warehouses (id, name, contact_name, contact_phone, status, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000801', 'Magazijn Brugge', 'Mia Claes',
        '+3250000001', 'active', :u);

INSERT INTO inventory (id, product_id, warehouse_id, quantity_on_hand, quantity_reserved,
                       minimum_stock, maximum_stock, currency_code, status, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000901', '0190aaaa-0000-7000-8000-000000000601',
        '0190aaaa-0000-7000-8000-000000000801', 0, 0, 0, 500, 'EUR', 'active', :u),
       ('0190aaaa-0000-7000-8000-000000000902', '0190aaaa-0000-7000-8000-000000000602',
        '0190aaaa-0000-7000-8000-000000000801', 0, 0, 0, 500, 'EUR', 'active', :u);

-- The release's trigger books the movements on the stock.
INSERT INTO inventory_movements (inventory_id, movement_type, quantity, unit_price, tax_id,
                                 movement_date, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000000901', 'in', 40, 12.50,
        '0190aaaa-0000-7000-8000-000000000401', now() - interval '60 days', :u),
       ('0190aaaa-0000-7000-8000-000000000901', 'out', -15, 12.50,
        '0190aaaa-0000-7000-8000-000000000401', now() - interval '30 days', :u),
       ('0190aaaa-0000-7000-8000-000000000902', 'in', 10, 20.00,
        '0190aaaa-0000-7000-8000-000000000401', now() - interval '20 days', :u);

INSERT INTO worksheets (id, display_id, display_year, display_seq, customer_id, status,
                        description, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000001001', 'KLP-MLP-2026-00001', 2026, 1,
        '0190aaaa-0000-7000-8000-000000000301', 'open', 'Onderhoud bedrijfsfietsen', :u);

INSERT INTO tasks (worksheet_id, service_id, currency_code, quantity, price, tax_id,
                   status, priority, description, created_by_id)
VALUES ('0190aaaa-0000-7000-8000-000000001001', '0190aaaa-0000-7000-8000-000000000701',
        'EUR', 2, 45.00, '0190aaaa-0000-7000-8000-000000000401', 'open', 'normal',
        'Remmen afstellen', :u);

INSERT INTO document_counters (document_type, year, last_value) VALUES ('worksheet', 2026, 1);
