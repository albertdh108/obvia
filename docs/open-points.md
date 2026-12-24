# Open points

Features agreed with the owner that are postponed. Check this list when a
new section starts.

| Since | Point | When |
|---|---|---|
| 24 Dec 2026 | Payment follow-up and aged balances built (`docs/followup.md`); open for the accountant: interest per half year on the open amount (not per payment date); the 2026 commercial rates (10.5 %, from secondary sources); a consumer is a natural person without VAT number; revenue account and VAT of the interest invoice; the 40 euro indemnity charged once per invoice (an interest invoice records it); the last level repeated every 14 days as in Odoo; Hungarian rules (no pack data); receivable and payable accounts 400/401 and 440/441 (404/444, 406/446, 407 left out) (decision 28, rights, approved by the owner on 24 Dec 2026) | with the accountant and the owner |
| 23 Dec 2026 | Belgian rules still in shared code (issue #7 inventory): opening balances read customer references as Belgian OGM (`opening_balances/dto.rs` `parse_reference`); the account field "fiche 281.50 box" is checked against the Belgian boxes whatever the pack (`accounts/dto/user_input.rs`); the Peppol legal registration is decided by `country == "BE"` (`peppol/identifiers.rs`, `land-nl` moves it into the pack as `peppol_registration`); the VAT number check knows the Belgian mod 97 by prefix (`common/types/vat_number.rs`, a rule of the number's country, fine for now); the VAT return screen has the Belgian form layout and the XML button without asking the pack's filing (`land-nl` adds `filing` and a layout); a company of unknown country (legacy pack) keeps CODA, the MAR chart and the OGM, and the purchase screen counts it as Belgian for the reverse-charge default | move each behind the pack when a second pack needs it |
| 23 Dec 2026 | Opening-balance CSV: a file that is not UTF-8 is read as Windows-1252. A Windows-1250 file (Central European Excel, e.g. Hungarian ő, ű) then shows wrong letters in contact names, so contacts are not found by name. Possibly: choose the encoding in the preview, as the separator and header already are | issue #8 follow-up, when a user needs it |
| 23 Dec 2026 | Stock movements: a linked reversal (one action that books the opposite movement and a corrected one) instead of two manual movements; deleting a booked movement still changes the history | issue #8 follow-up |
| 19 Dec 2026 | Orders: a delivery address per order or contact (today the billing address) | when the owner needs it |
| 19 Dec 2026 | Orders: changing a confirmed order (today cancel and make a new one, only before delivery and invoicing) | when needed |
| 19 Dec 2026 | Stock reservation when an order is confirmed (`sales-orders.md`, "Why not the reservations") | when needed |
| 19 Dec 2026 | Two-factor required for the boekhouder, who has nearly all rights since decision 26 | for the owner |
| 18 Dec 2026 | Run the Intervat XSD check (`test_xml_validates_against_the_official_xsds`) in CI. The XSDs of the FPS Finance cannot go into the repository: they are published (Intervat technical documentation) without a licence that allows redistribution (`backend/testing/xsd/README.md`, `THIRD_PARTY_NOTICES.md`). Ask the FPS Finance for permission, or have CI download them from financien.belgium.be at run time (network in CI, the URLs can change) | issue #6, when the licence is settled |
| 18 Dec 2026 | Client listing: a final sales document keeps its copy of the customer's VAT number, so a Belgian number with a wrong check number that blocks the XML (issue #6) can only be fixed by a credit note and a new invoice. Possibly: take the customer's current number when it is a valid Belgian number, shown as a correction (accountant to confirm) | when it occurs |
| 18 Dec 2026 | Password reset (`/elfelejtett_jelszo/<id>`) and e-mail verification (`/email_megerosites/<id>`) links carry their token in the path, like the invitation link did before R4a. `Referrer-Policy: no-referrer` (API header and `index.html` meta tag) already keeps it out of the referrer; move the token to the fragment (backend link, frontend route) | with R4b or the next auth work |
| 10 Dec 2026 | Direct filing in Intervat instead of uploading the XML | after section 8 |
| 10 Dec 2026 | Corrections of earlier periods in the intra-Community listing | after section 8 |
| 4 Dec 2026 | Peppol webhooks instead of polling (needs a public address) | after section 7 |
| 4 Dec 2026 | Peppol Invoice Response (accept/refuse) and Message Level Response | after section 7 |
| 4 Dec 2026 | Country formats Factur-X, XRechnung; other Peppol providers | with the country packs |
| 4 Dec 2026 | Read CAMT.053 bank statements besides CODA | after section 6 |
| 4 Dec 2026 | Fetch bank statements automatically (bank or Codabox) | after section 6 |
| 23 Dec 2026 | Supplier payments built (`docs/payments.md`); still open: check the BBA convention of the structured communication in the SEPA file against the Febelfin guide (could not be downloaded); weekends and TARGET2 holidays in the execution date (rolled by the bank today); matching payments on a posted statement (only drafts now); the stricter EPC "SEPA" XSD besides the ISO one; an IBAN changed outside the contact screens (Peppol import) has no known changer, so only the trust step guards it; how each bank reports a batch booked as one line in CODA (batch reference or not); decision 27 (rights) for the owner | with the owner and the first real batch |
| 4 Dec 2026 | Cash journal (cash payments) | later |
| 3 Dec 2026 | Read purchase invoices automatically via Peppol | in section 7 (`docs/peppol.md`) |
| 3 Dec 2026 | Approval of a purchase invoice before it is posted | after section 5, when needed |
| 3 Dec 2026 | Link a purchase invoice to stock (receipt in a warehouse) | after section 5 |
| 23 Dec 2026 | Special VAT regimes built (`docs/vat-regimes.md`); open for the accountant: wording of the co-contractor mention, deferral without licence, customs base in 81-83, margin rates other than 21 % and the global method, corrections of a customs declaration, non-deductible import VAT, stock tracking for second-hand goods | with the accountant |
| 30 Nov 2026 | Simplified (single-entry) bookkeeping as an option | later |
| 30 Nov 2026 | Opening balances and year-end closing | section 9 |
