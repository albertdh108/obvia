# Towards a European ERP

Plan to turn Obvia from a Hungarian/Belgian ERP into one that any company in
the EU can use, without forks per country. Agreed with the owner on 4 Dec 2026;
nothing here is built yet.

## Where we stand

The fork is 87 commits ahead of `kovacsdavid/obvia` main (9 upstream commits
not yet merged: postal code lookup, list order). About 62,800 lines added in
429 files: accounting core, quotes, invoices, credit notes, purchases, bank
statements (CODA), translation (nl/fr/en next to hu), Belgian basis.

Country-specific today:

| Country | Where |
|---|---|
| Hungary | addresses (street type, settlement list by postal code), tax categories, Hungarian defaults in forms |
| Belgium | chart of accounts `be_mar.json`, VAT number check (mod 97), structured reference (OGM), CODA, legal mentions, KBO wording |

These are spread over the modules. A second Belgian-style country would mean
editing the same modules again. The plan below gathers them in country packs.

## Principle: neutral core, country packs, EU layer

1. **Core** knows nothing of any country: double-entry bookkeeping, journals,
   documents, contacts, stock, bank lines, posting rules.
2. **EU layer**: what is the same in all member states (EU VAT directive,
   EN 16931, SEPA, IBAN, ISO 20022, VIES, OSS, EC Sales List, ViDA).
3. **Country pack** per country: data first (JSON/SQL), code only where a
   format demands it. A company picks its country at creation; the pack
   installs its chart of accounts, VAT rates, journals and reports.

## 1. Core (refactor, no new features)

- **Tax engine**: one function decides rate, category (S/Z/E/AE/K/G/O of
  EN 16931) and legal text from: seller country, buyer country, buyer is a
  business with a valid VAT number, goods or services, place of supply. Today
  this sits partly in sales, partly in purchases. Upstream (David) works on a
  VAT engine: align with him first.
- **Payment reference** as an interface: BE structured reference (OGM), the
  international RF reference (ISO 11649, usable everywhere), NL betalingskenmerk,
  FI viitenumero.
- **Address format** per country (fields, order, required parts) instead of
  the Hungarian form with exceptions.
- **Company identifiers** per country with their Peppol scheme: BE KBO
  (0208), NL KVK (0106), FR SIREN/SIRET (0002/0009), DE Leitweg-ID (0204),
  IT Codice Fiscale, generic VAT (99xx).
- **Report engine**: a report is data (boxes = sums of accounts or tax tags),
  so a VAT return or annual account is a definition per country, not code.

## 2. EU layer

| Standard | What | Status |
|---|---|---|
| EN 16931 / Peppol BIS 3.0 | structured e-invoice (UBL) in and out | section 7 |
| Country CIUS | XRechnung (DE), Factur-X/ZUGFeRD (FR, DE: PDF with XML), FatturaPA (IT, via SdI), KSeF (PL) | per pack |
| SEPA | pain.001 payments, pain.008 direct debit, camt.053 statements | after section 6 |
| VIES | check a customer's VAT number online | small, soon |
| OSS / IOSS | VAT on B2C distance sales to other member states, quarterly return | after section 8 |
| EC Sales List / Intrastat | intra-EU listings | section 8 (BE first) |
| SAF-T | audit file (PT, PL, NO, LT, RO, LU, AT...) | per pack |
| ViDA | EU e-reporting of intra-EU B2B transactions (from 2030) | later; EN 16931 makes it easy |
| ECB rates | daily exchange rates for invoices in foreign currency | soon |
| GDPR | export and erase a person's data, retention terms | core |
| Languages | 24 official languages; first nl, fr, en, de, hu | ongoing |

## 3. Country packs

Each pack holds: chart of accounts, VAT rates and tags, report definitions
(VAT return, listings, annual account), legal mentions, identifiers,
e-invoicing channel, bank format, year-end rules, translations.

| Order | Country | Why | Specials |
|---|---|---|---|
| 1 | Belgium | done for a large part | MAR, CODA, Intervat XML, NBB annual account (XBRL), 281.50 |
| 2 | Hungary | upstream already there | NAV Online Számla (real-time reporting), Hungarian chart |
| 3 | Netherlands | close to Belgium, Peppol, proves the pack design | RGS chart, OB-aangifte, ICP |
| 4 | Germany | large market, e-invoice reception compulsory since 2025 | SKR03/SKR04, XRechnung, ZUGFeRD, ELSTER UStVA, GoBD |
| 5 | France | e-invoicing via platforms (PDP) from Sep 2026 | PCG, Factur-X, FEC file, CA3 |
| later | Spain, Italy, Poland, ... | own clearance systems | Verifactu/SII, SdI, KSeF |

Belgium stays the reference pack: each rule we add for Belgium is first
checked against "would another country need the same in another form?".

## Phases

| Phase | Content | Size |
|---|---|---|
| A | Gather Belgian code in a BE pack; tax engine, address format, payment reference and identifiers as interfaces; company country chooses the pack | 2 to 3 sections' worth |
| B | EU layer part 1: Peppol (section 7), VIES, RF reference, ECB rates, camt.053, SEPA payments | with sections 7 and 8 |
| C | Report engine; BE VAT return and listings as its first definitions (section 8) | section 8 |
| D | NL pack as the proof that a new country needs data, not code | 1 section |
| E | Talk to upstream: Hungarian code into an HU pack, packs in the main project | parallel |
| F | DE and FR packs, OSS, SAF-T | later |

## Decisions (owner, 4 Dec 2026)

1. Section 7 (Peppol) is built through the new interfaces (tax engine,
   identifiers); the rest of phase A follows after.
2. Second country after Belgium: the Netherlands.
3. The country-pack design is proposed upstream once phase A works.
4. Upstream changes are merged regularly.
