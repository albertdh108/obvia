# Hungary

Complete pack: the Hungarian behaviour of upstream Obvia (address layout,
VAT categories). The code moves here in step A6 (`docs/country-pack.md`).

Facts marked "to verify" are to be checked against the source before they
are relied on.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT categories (AK, AAM, TAM, KBAET, ...) and rates 27, 18, 5 % | Áfa tv. (Act CXXVII of 2007; to verify: § 82 and annex 3) | categories yes (upstream); rates as data: later |
| Real-time invoice reporting to the tax authority (NAV Online Számla) | to verify: Áfa tv. and NGM decree 23/2014; compulsory for all invoices since 2021 | no |
| Retention of accounting documents: 8 years | to verify: Számviteli tv. (Act C of 2000) § 169 | not enforced yet |
| Address layout (public space type, building, stairway, floor, door) | postal practice (to verify: Magyar Posta addressing rules) | yes (upstream), `address.json` |
| Payment reference | none prescribed; decision 12: no Belgian structured reference from step A6 | today an OGM is printed (to be removed in A6) |
