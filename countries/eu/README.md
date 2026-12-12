# EU level

What holds in every member state, written once and used by every country
pack. The data files come in step A2 (`docs/country-pack.md`).

| Subject | Content | Source |
|---|---|---|
| Member states | ISO code and VAT prefix (EL for Greece, XI for Northern Ireland for goods), dated | Council Directive 2006/112/EC art. 5; to verify: the list of prefixes in VIES |
| VAT categories | S, Z, E, AE, K, G, O, L, M (code list UNCL5305) as used in e-invoices | EN 16931-1:2017; Peppol BIS Billing 3.0 code lists |
| Intra-Community supply, reverse charge | the rules behind categories K and AE | Directive 2006/112/EC art. 138 and 196 |
| E-invoices | EN 16931 semantic model, Peppol BIS Billing 3.0 (UBL) | Directive 2014/55/EU; OpenPeppol |
| Participant identifiers | EAS scheme codes (0208, 9925, 0106, ...) | Peppol code lists (EAS) |
| IBAN | format and check digits | ISO 13616 |
| Creditor reference | RF reference | ISO 11649 |
| VAT numbers | format per member state, online check | VIES (European Commission) |
| OSS / IOSS | VAT on distance sales to consumers in other member states | Directive (EU) 2017/2455; to verify: articles after the 2021 changes |
| ViDA | e-reporting of intra-EU B2B supplies | Directive (EU) 2025/516; to verify: dates of application |

## Files

| File | Lists | Used by |
|---|---|---|
| `member_states.json` | `member_states` (ISO code as key, VAT prefix, VAT number format; GB until 2020-12-31), `other_vat_areas` (XI) | VAT return region, reverse charge default on purchases, 281.50 (EU VAT number), VAT number format |
| `vat_categories.json` | S, Z, E, AE, K, G, O, L, M; `general` false for L and M (Spanish territories only) | tax categories outside Hungary |
| `identifier_schemes.json` | Peppol EAS codes: VAT number per country, 0208 (Belgian register) | Peppol participant identifiers |

Code: `backend/src/countries/eu.rs`, which also holds the IBAN check
(ISO 13616) and the RF creditor reference (ISO 11649).

Greece: the key is the ISO code GR, the VAT prefix is EL (art. 215). A VAT
number typed as GR... still counts as Greek where the old code accepted it
(281.50). Northern Ireland (XI) is not a member state: it is in
`other_vat_areas` with `goods_only`, and counts as EU only where the old code
counted it (the region of a party in the VAT return), not for the reverse
charge default on purchases or for 281.50.

Status in Obvia: categories, EN 16931 and Peppol BIS 3.0 are implemented
(sections 2 and 7); the three EU country lists of the server are one list
since step A2. The screens still have their own list
(`frontend/.../purchases/lib/lines.ts`, ISO codes); it goes when the screens
get country data from the server (step A5). VIES online checks, OSS and ViDA
are not implemented.
