/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

-- Peppol e-invoicing (docs/peppol.md).

-- Customers: the Peppol identifier and whether it is registered.
ALTER TABLE customers ADD COLUMN peppol_id varchar(100);
ALTER TABLE customers ADD COLUMN on_peppol boolean;
ALTER TABLE customers ADD COLUMN peppol_checked_at timestamptz;

-- Settings of the company.
ALTER TABLE invoicing_settings ADD COLUMN peppol_enabled boolean NOT NULL DEFAULT false;
-- The company at the provider; a ref of another provider does not count.
ALTER TABLE invoicing_settings ADD COLUMN peppol_provider varchar(30);
ALTER TABLE invoicing_settings ADD COLUMN peppol_company_ref varchar(100);
ALTER TABLE invoicing_settings ADD COLUMN peppol_verification_url text;
ALTER TABLE invoicing_settings ADD COLUMN default_expense_account_id uuid
    REFERENCES accounting_accounts (id);

-- Tax rates: the code of the exemption reason (EN 16931 BT-121, VATEX list).
ALTER TABLE taxes ADD COLUMN exemption_reason_code varchar(30);
UPDATE taxes SET exemption_reason_code = CASE tax_category
        WHEN 'K' THEN 'VATEX-EU-IC'
        WHEN 'AE' THEN 'VATEX-EU-AE'
        WHEN 'G' THEN 'VATEX-EU-G'
        WHEN 'O' THEN 'VATEX-EU-O'
    END
WHERE tax_category IN ('K', 'AE', 'G', 'O');

CREATE TABLE peppol_documents (
    id                   uuid PRIMARY KEY DEFAULT uuidv7(),
    direction            varchar(3) NOT NULL CHECK (direction IN ('out', 'in')),
    -- invoice or credit_note
    document_type        varchar(20) NOT NULL DEFAULT 'invoice'
                         CHECK (document_type IN ('invoice', 'credit_note', 'other')),
    invoice_id           uuid REFERENCES invoices (id),
    purchase_invoice_id  uuid REFERENCES purchase_invoices (id) ON DELETE SET NULL,
    provider             varchar(30) NOT NULL,
    provider_document_id varchar(100),
    counterparty_id      varchar(100),
    status               varchar(20) NOT NULL
                         CHECK (status IN ('queued', 'sent', 'delivered', 'failed',
                                           'received', 'imported')),
    -- Provider or own findings: [{"rule": ..., "message": ...}].
    errors               jsonb NOT NULL DEFAULT '[]',
    -- Received documents that could not become a draft: why.
    import_error         text,
    -- Received documents: the payable amount of the UBL, compared with
    -- the draft purchase invoice.
    ubl_total            numeric(15, 2),
    xml                  text NOT NULL,
    created_by_id        uuid REFERENCES users (id),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, provider_document_id),
    CHECK ((direction = 'out') = (invoice_id IS NOT NULL)),
    CHECK (direction = 'in' OR purchase_invoice_id IS NULL),
    CHECK (direction = 'out' OR status IN ('received', 'imported')),
    CHECK (direction = 'in' OR status IN ('queued', 'sent', 'delivered', 'failed'))
);

-- A document goes out at most once, except after a failure.
CREATE UNIQUE INDEX peppol_documents_one_live_send
    ON peppol_documents (invoice_id)
    WHERE direction = 'out' AND status <> 'failed';
CREATE UNIQUE INDEX peppol_documents_one_purchase
    ON peppol_documents (purchase_invoice_id)
    WHERE purchase_invoice_id IS NOT NULL;
CREATE INDEX peppol_documents_open
    ON peppol_documents (status)
    WHERE status IN ('queued', 'sent', 'received');
