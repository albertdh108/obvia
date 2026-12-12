# Germany

Not complete: documentation and basic data come in step A8
(`docs/country-pack.md`); declarations and e-invoicing in later phases. A
company cannot choose this country yet.

Facts marked "to verify" are to be checked against the source before they
are relied on.

## Legislation for ERP software

| Rule | Source | In Obvia |
|---|---|---|
| VAT rates 19, 7 % | UStG § 12 | no |
| GoBD: proper bookkeeping, no changes after posting, procedure documentation, data access for audits | BMF letter on GoBD (to verify: latest version) | partly (posted entries cannot change) |
| E-invoice reception compulsory since 1 January 2025; issuing in phases 2027/2028 | Wachstumschancengesetz (to verify), UStG § 14 | reception of Peppol UBL only |
| E-invoice formats XRechnung, ZUGFeRD / Factur-X | EN 16931 CIUS; to verify: versions | no |
| VAT pre-return (UStVA) via ELSTER | UStG § 18; ELSTER / ERiC | no |
| Retention: 10 years for books, 8 years for invoices | to verify: AO § 147 after the Bürokratieentlastungsgesetz IV | no |
| Chart of accounts: SKR03 and SKR04 | no chart is prescribed by law; SKR03/SKR04 are DATEV's standard charts. Decision 9: shipped with their usual account numbers, data written by us from public sources | no (step A8) |
