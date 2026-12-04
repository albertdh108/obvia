# Peppol e-invoicing

Design of sending sales invoices and credit notes, and receiving purchase
invoices, as structured e-invoices over the Peppol network. Builds on sales
(`docs/invoicing.md`), purchases (`docs/purchases.md`) and follows the plan
in `docs/european-standard.md` (EU layer, identifiers per country).

In Belgium structured B2B e-invoices are compulsory since 1 January 2026.

## Decisions (owner, 4 Dec 2026)

1. **Access point through a provider.** Obvia does not run its own access
   point (that needs OpenPeppol membership and certification). A provider
   interface, first implementation Recommand (Belgian, open source AGPL-3.0,
   REST API, free playground; https://docs.recommand.eu). Other providers
   can be added behind the same interface.
2. **Ask at making final.** Making a sales invoice or credit note final asks
   "send via Peppol?", checked by default when the customer is on Peppol.
   Also a "Send via Peppol" button on a final document not yet sent.
3. **Unknown supplier** on a received invoice is created automatically (name,
   VAT number, enterprise number, address, IBAN from the invoice).
4. **Received lines** are taken over one by one, with the supplier's default
   expense account.
5. **Problems** (refused, not delivered, invalid) are shown on the document
   and the lists get a filter "Peppol problem".
6. **Playground first.** Until the owner says otherwise, only the provider's
   test environment is used; nothing goes over the real network.

## Standard

- **Peppol BIS Billing 3.0** (UBL 2.1 `Invoice` and `CreditNote`), the
  Peppol profile of EN 16931. Customization ID
  `urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0`,
  profile `urn:fdc:peppol.eu:2017:poacc:billing:01:1.0`.
- **Participant identifiers** `scheme:value`. A per-country function gives
  the identifier of a party (first step of phase A in
  `docs/european-standard.md`): Belgium `0208` + enterprise number (the
  10 digits of the BE VAT number, or the enterprise number of a party
  without VAT number); Netherlands `0106` (KVK) later; fallback the VAT
  scheme of the country (`9925` for BE VAT, `9944` NL, ...).
- **Tax categories** S/Z/E/AE/K/G/O as already stored on the tax rates
  (section 2); exemption reason text and code (`VATEX-EU-AE`, `VATEX-EU-IC`,
  `VATEX-EU-G`, ...) from the tax rate.
- **Payment**: means code 30 (credit transfer) or 58 (SEPA) with the seller
  IBAN/BIC; the structured reference as `PaymentID`.
- **PDF** of the document embedded as `AdditionalDocumentReference`
  (base64, `application/pdf`), so receivers without a viewer see our layout.
- **Rounding** per EN 16931: line net amounts and VAT per category with two
  decimals; document totals equal the sums (BR-CO rules).

## Rules

### Sending

- Only final invoices and credit notes of a business customer (customer type
  legal) with a VAT number or enterprise number. Private customers get the
  PDF by e-mail as now.
- **Recipient lookup** (`verify` at the provider) when the customer form is
  saved and before sending; result cached on the customer
  (`peppol_id`, `peppol_checked_at`, `on_peppol`).
- **Own checks before sending**, reported as field errors in the user's
  language: seller and buyer name, address with country, seller VAT number,
  buyer identifier, at least one line, a tax category per line, exemption
  reason for E/AE/K/G/O, credit note referring to its invoice (BT-25).
- The UBL is built from the copied seller and customer data on the document
  (never from the current contact), stored with the document (`peppol_documents.xml`)
  and sent as raw XML (`documentType: xml`).
- A document is sent at most once; sending again is only possible after a
  definitive failure (refused, invalid), and creates a new attempt.
- **Status** per attempt: `queued`, `sent`, `delivered`, `failed`
  (with the provider's errors). Updated by polling the provider (background
  task every 5 minutes per company with open attempts, plus a "refresh"
  button). Webhooks later (they need a public address).

### Receiving

- Background task every 15 minutes (and a "fetch now" button): read the
  provider inbox per company, store the UBL and its validation result, mark
  as read at the provider.
- Each received invoice or credit note becomes a **draft purchase invoice**
  (`docs/purchases.md`) with:
  - supplier found by Peppol identifier, else VAT number, else enterprise
    number; created automatically when not found (decision 3), flagged
    `is_supplier`;
  - supplier's number = BT-1, dates BT-2 and BT-9, notes from BT-22;
  - one line per invoice line (decision 4): description, quantity, unit
    price, tax rate matched by category and percentage, expense account of
    the supplier, else the default expense account of the purchase settings;
  - reverse charge when the lines carry category AE or K;
  - the embedded PDF (if any) and the UBL itself as attachments.
- A received document that cannot be turned into a draft (no matching tax
  rate, unparseable) is kept in a "Peppol inbox" list with the reason, so
  nothing is lost; the user can retry after fixing the setting.
- The same provider document id is never imported twice; the supplier
  number check of purchases still applies.
- The amounts on the draft are compared with the totals in the UBL; a
  difference is shown as a warning on the draft.

## Data

```sql
ALTER TABLE customers ADD COLUMN peppol_id varchar(100);
ALTER TABLE customers ADD COLUMN on_peppol boolean;
ALTER TABLE customers ADD COLUMN peppol_checked_at timestamptz;

ALTER TABLE invoicing_settings ADD COLUMN peppol_enabled boolean NOT NULL DEFAULT false;
ALTER TABLE invoicing_settings ADD COLUMN peppol_company_ref varchar(100); -- company id at the provider
ALTER TABLE invoicing_settings ADD COLUMN default_expense_account_id uuid
    REFERENCES accounting_accounts (id);

CREATE TABLE peppol_documents (
    id                  uuid PRIMARY KEY DEFAULT uuidv7(),
    direction           varchar(3) NOT NULL CHECK (direction IN ('out', 'in')),
    invoice_id          uuid REFERENCES invoices (id),
    purchase_invoice_id uuid REFERENCES purchase_invoices (id),
    provider            varchar(30) NOT NULL,
    provider_document_id varchar(100),
    counterparty_id     varchar(100),       -- scheme:value
    status              varchar(20) NOT NULL
                        CHECK (status IN ('queued', 'sent', 'delivered', 'failed',
                                          'received', 'imported', 'rejected')),
    errors              jsonb NOT NULL DEFAULT '[]',
    xml                 text NOT NULL,
    created_by_id       uuid REFERENCES users (id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, provider_document_id)
);
```

Provider credentials (API key id and secret, playground or live, base URL)
belong to the installation, in `config/default.toml` under `[peppol]`,
never in the database or in git. One provider team serves all companies of
the installation; each company has its own `peppol_company_ref`.

## Server

- `common/peppol/`: `PeppolProvider` trait (`register_company`,
  `verify_participant`, `send_xml`, `delivery_status`, `inbox`,
  `fetch_document`, `mark_read`); `RecommandProvider` (reqwest, HTTP Basic);
  `MockProvider` for tests and for running without credentials.
- `tenant/peppol/`: UBL writer (invoice, credit note), UBL reader, own
  checks, participant identifiers per country, background tasks, routes.
- Routes:

| Path | Calls |
|---|---|
| `/api/peppol` | GET `/status` (enabled, provider, playground, company registered), POST `/register_company` (registers the own company at the provider; returns the verification URL the owner must open), POST `/verify_customer` (`{ customer_id }`), POST `/send` (`{ invoice_id }`), POST `/refresh` (statuses), POST `/fetch` (inbox now), GET `/inbox` (received documents not imported, with reason), POST `/retry_import` (`{ id }`), GET `/xml?id=` (download UBL) |
| `/api/invoices` | finalize takes `send_peppol` ("true"/"false"); get/list add `peppol_status`, `peppol_errors`; list filter `peppol_problem` |
| `/api/purchase_invoices` | get/list add `peppol_received` and the UBL total difference warning |
| `/api/customers` | get adds `peppol_id`, `on_peppol`, `peppol_checked_at` |

- Tests: UBL writer output for fixtures (BE domestic 21 %, mixed rates,
  intra-EU AE, export G, credit note), checked against the main EN 16931 and
  Peppol rules in our own test set; UBL reader on fixtures in the style of
  real Peppol invoices (fictitious data only); provider calls with the mock;
  background task idempotence.

## Screens

- **Invoicing settings, Peppol card**: provider and mode (playground/live,
  read-only from the server config), own Peppol identifier, "register
  company" with the verification link, enable switch, default expense
  account for received invoices.
- **Customer**: Peppol identifier and "on Peppol: yes/no (checked on ...)".
- **Make final dialog** of invoices and credit notes: checkbox "Send via
  Peppol" (decision 2).
- **Invoice view**: Peppol status badge, errors, "Send via Peppol", "Download
  UBL"; list column/badge and filter "Peppol problem".
- **Purchase invoices**: badge "via Peppol" and the total difference warning;
  a "Peppol inbox" page for documents that could not be imported, with retry.

## Not now (see `docs/open-points.md`)

- Webhooks instead of polling; Invoice Response (accept/refuse a received
  invoice) and Message Level Response; other providers; self-billing;
  French and German formats (Factur-X, XRechnung) as country CIUS.
