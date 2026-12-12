# Germany

Not complete: a company cannot choose this country yet (`pack.json`,
`"complete": false`). This folder holds the legislation that bears on ERP
software and the basic data (step A8 of `docs/country-pack.md`). There is
no German code in Obvia yet: no declarations, no e-invoicing.

Facts marked "to verify" are to be checked against the source before they
are relied on. The texts of UStG § 12, § 14, § 27, § 27a, § 28 and AO
§ 147 were read on gesetze-im-internet.de in December 2026.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT rates 19 % and 7 % | [UStG § 12 Abs. 1 and 2](https://www.gesetze-im-internet.de/ustg_1980/__12.html) | data only (`vat_rates.json`) |
| 16 % and 5 % from 1 July to 31 December 2020 | [UStG § 28 Abs. 1 and 2](https://www.gesetze-im-internet.de/ustg_1980/__28.html) | data only |
| 0 % for photovoltaic systems up to 30 kW (peak) and their installation | [UStG § 12 Abs. 3](https://www.gesetze-im-internet.de/ustg_1980/__12.html); since 1 January 2023 (to verify) | data only |
| E-invoice: an invoice in a structured electronic format that allows electronic processing, following the European standard (Directive 2014/55/EU) | [UStG § 14 Abs. 1](https://www.gesetze-im-internet.de/ustg_1980/__14.html) | reception of Peppol UBL only |
| Every company must be able to receive e-invoices for supplies after 31 December 2024; paper or other formats are allowed until 31 December 2026, and until 31 December 2027 for issuers with a turnover of at most 800 000 euro in the year before, or for EDI | [UStG § 27 Abs. 38](https://www.gesetze-im-internet.de/ustg_1980/__27.html) | no |
| Formats XRechnung and ZUGFeRD / Factur-X | to verify: BMF letters on the e-invoice and the KoSIT standard | no |
| B2G: XRechnung with the Leitweg-ID of the buyer | to verify: E-Rechnungsverordnung (ERechV) | no |
| Mentions on an invoice | UStG § 14 Abs. 4 (to verify the numbers) | no |
| GoBD: proper bookkeeping, no change after posting, procedure documentation, data access for audits | BMF letter on the GoBD (to verify: latest version) | partly (posted entries cannot change) |
| VAT pre-return (UStVA) and summary statement (ZM) via ELSTER | UStG § 18 and § 18a (to verify); ELSTER / ERiC | no |
| Retention: 10 years for books, records, inventories, annual accounts; 8 years for accounting vouchers (Buchungsbelege); 6 years for business letters and other documents; from the end of the calendar year | [AO § 147 Abs. 1, 3 and 4](https://www.gesetze-im-internet.de/ao_1977/__147.html) | no |
| E-Bilanz: the balance sheet and profit and loss account to the tax office in the taxonomy | to verify: EStG § 5b | no |
| Identifiers: USt-IdNr., Steuernummer, Leitweg-ID, Handelsregister | [UStG § 27a](https://www.gesetze-im-internet.de/ustg_1980/__27a.html) (gives no format); others to verify | data only (`identifiers.json`) |
| Address: street, house number, Postleitzahl of 5 digits, place | to verify: Deutsche Post, DIN 5008 | data only (`address.json`) |
| Chart of accounts | no chart is prescribed by law; SKR 03 and SKR 04 are DATEV's standard charts (decision 9) | data only (`skr03.json`, `skr04.json`) |

## Files

| File | Content | Source |
|---|---|---|
| `pack.json` | country, `complete: false` | |
| `vat_rates.json` | 19 % (default) and 7 %, 16 % and 5 % in the second half of 2020, 0 % photovoltaics, intra-Community supply, reverse charge, export, exempt; dated (the keys `standard` and `reduced` carry the versions 19/16/19 and 7/5/7) | UStG § 12, § 28 |
| `versions.json` | the two charts with their source | DATEV |
| `skr03.json`, `skr04.json` | the same 98 accounts, each with its SKR 03 or SKR 04 number, a German and an English name | numbers checked against DATEV's PDFs 2026 |
| `identifiers.json` | USt-IdNr., Steuernummer, Leitweg-ID, Handelsregisternummer | to verify per entry |
| `address.json` | the address form | to verify |

About the charts (decision 9):

- DATEV publishes SKR 03 and SKR 04 as free PDFs
  ("Standardkontenrahmen (SKR 03)" Art.-Nr. 11174 and "(SKR 04)" Art.-Nr.
  11175, valid for 2026). The PDFs say that reproduction is not allowed.
  Obvia therefore takes only the account numbers, for a selection of 98
  accounts a small company needs (cash, bank, receivables, payables, VAT
  per rate, revenue per rate, purchases, the usual expenses, capital,
  provisions, opening balances). The names are short names written by
  Obvia, often the usual HGB term.
- Not taken from Odoo's `l10n_de`.
- The full charts have about 1,400 (SKR 03) and 1,600 (SKR 04) accounts.
  A company adds the accounts it needs; to decide: whether the pack
  should ship more.
- DATEV's "automatic accounts" (Automatikkonten) with a fixed VAT key are
  a function of DATEV, not of the number. Obvia does not copy that
  behaviour; the VAT of a line comes from its rate.
- DATEV publishes changes every year (Kontenrahmenänderungen); the
  numbers are to be checked against each new edition.

## Missing before the pack can be marked complete

| What | Why |
|---|---|
| Verify every "to verify" above | no rule is relied on without the source |
| German pack code (`backend/src/countries/de.rs`) with `setup.json`: languages (German is not one of the four languages of the screens yet), identifiers, accounts for receivables, payables, VAT and bank | onboarding installs the pack |
| German as a language of the screens, or a decision to start in English | German users |
| Chart loader for charts with German and English names only | install SKR 03 or SKR 04 |
| XRechnung and ZUGFeRD / Factur-X, sending and receiving | e-invoicing, compulsory for issuing from 2027/2028 |
| UStVA and ZM via ELSTER (ERiC) | the declarations a German company must file |
| GoBD: procedure documentation, export of the data for tax audits (to verify: format) | audit access |
| Mentions on the invoice (§ 14 Abs. 4 UStG) | compulsory mentions |
