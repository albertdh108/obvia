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

Status in Obvia: categories, EN 16931 and Peppol BIS 3.0 are implemented
(sections 2 and 7); the EU country list exists three times in the code and
becomes one list here in step A2. VIES, OSS and ViDA are not implemented.
