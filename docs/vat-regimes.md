# Special VAT regimes (Belgium)

Three regimes of the Belgian VAT return that the normal sales and purchase
flow did not cover: the co-contractor for works on immovable property, the
import of goods from outside the EU (the United Kingdom included) and the
margin scheme for second-hand goods. Built 23 Dec 2026 on branch
`btw-regimes`; item "special VAT regimes" of
`docs/functional-decomposition.md`.

## Where the code is

| Part | Place |
|---|---|
| Grid rules (data) | `countries/be/vat_return_grids.json` and `_2010.json`: a reverse-charge rule for a Belgian supplier, `margin`, `imports` |
| Legal mentions (data) | `countries/be/legal_mentions.json`: `AE_immovable_works`, `E_margin` (field `supply`) |
| Pack engine | `backend/src/tenant/vat_return/pack.rs`: `Supply::ImmovableWorks`, `Supply::Margin`, `MarginRule`, `ImportRules`, `Pack::import_grids` |
| Regime module | `backend/crates/vat-regimes/src/`: `margin.rs` (VAT on the margin), `imports/` (customs declarations: model, dto, repository, service, handler, routes). No Belgian grid code in it: the grids come from the pack. It only depends on the pack and the journal tables, so it can become its own crate |
| Migration | `backend/migrations/tenant/20261223131700_vat_regimes.*.sql` (also: one tax per rate, country, category **and supply kind**, so a margin tax can exist next to the art. 44 exemption; supply kind and rate of a tax fixed once used, see below) |
| Screens | `frontend/src/components/modules/import_declarations/` (list, form, the block on a purchase invoice); the supply kind in the tax form; the purchase price on a sales line; the setting in invoicing settings |

## Co-contractor (medecontractant)

A tax of category AE with supply kind `immovable_works` ("works on immovable
property").

| Side | Grids | Source |
|---|---|---|
| Seller (invoice without VAT) | 45 (credit note 49) | Form 625 instructions: grid 45 covers art. 20 KB nr. 1 |
| Buyer (purchase with reverse charge, Belgian supplier) | base 81/82/83 and 87, VAT 56 and 59 (credit note 85, 64/63) | Form 625: grid 87 includes works on immovable property (art. 20 KB nr. 1), VAT on 87 in 56 |

- The legal mention on the invoice and in Peppol (`TaxExemptionReason`,
  category AE): `AE_immovable_works` in nl/fr/en/hu, chosen in the tax form
  when the supply kind is picked. UBL category AE was already supported.
- Purchases: the existing reverse-charge switch; a new explicit pack rule
  for a Belgian supplier (87/56) before the catch-all.

## Import from outside the EU

The supplier's invoice is entered as a purchase invoice as before: the goods
go to grid 81/82/83 without VAT. The import VAT comes from a separate
document, the **customs declaration** (menu Purchases, "Import
declarations"):

| Field | Meaning |
|---|---|
| Number, date | MRN of the single administrative document, date of the declaration |
| Supplier, purchase invoices | the invoices of the goods (several possible) |
| Customs value, duties, other costs | the base is their sum unless typed in (art. 34 WBTW: duties and transport to the first destination in the EU belong to the base) |
| VAT | as on the declaration |
| Deferred (ET 14.000) | default from the invoicing setting "Licence ET 14.000"; changeable per declaration |
| Paid to | the customs or the forwarder who paid the VAT (not deferred only) |

Rules when saving:

- The number (MRN) is unique, whatever the case or spaces: the same
  declaration entered twice would deduct its VAT twice (unique index and a
  field error).
- Only **final** purchase invoices (not credit notes) of the declaration's
  **supplier** can be linked, and an invoice belongs to one declaration. The
  forwarder's own invoice (its fee, and the import VAT it paid and passes
  on) is not linked: the declaration already names the forwarder as the
  party paid. Because drafts cannot be linked, deleting a draft purchase
  invoice never meets a link.
- The supplier may also be the party that paid the VAT.

Finalizing books it in the purchase journal (late booking like purchases,
`docs/vat-return.md` decision 3) and makes it read-only:

| Case | Entry | Grids | Source |
|---|---|---|---|
| Paid to customs or forwarder | 411 VAT recoverable / 440 the payee | 59 | Form 625: 59 deductible VAT |
| Deferred, licence ET 14.000 | 411 / 451 VAT payable | 87 (base), 57 (VAT), 59 | FPS Finance, "Authorisation ET14000" (finance.belgium.be/en/enterprises/certificates/authorisation-et14000): VAT in 57, base in 87, deduction in 59 |

The VAT return drill-down of 57 and 59 opens the declaration. A final
declaration cannot be deleted, unlinked or reversed (DB triggers and the
journal).

**Forwarder risk.** The forwarder that paid the import VAT to customs
re-invoices it. That line of its invoice must not be booked as deductible
VAT next to the declaration (the declaration already deducts it in 59):
book it on the supplier account 440 against the declaration's debt, without
VAT. The purchase invoice screen warns when an invoice linked to a
declaration deducts VAT of the same amount as the declaration (a cheap
check, not a proof).

## Margin scheme (art. 58 par. 4 WBTW)

A tax of category E with supply kind `margin`, and a **purchase price per
unit** on the sales line (shown when that tax is chosen).

- VAT on the margin: margin = sale - purchase price (quantity x price);
  VAT = margin x 21/121 rounded to cents; base = margin - VAT; no VAT on
  the invoice (it may not be shown). A margin of zero or less gives no
  VAT. Finalizing an invoice without a purchase price is refused; so is a
  company whose pack has no margin scheme (own message).
- Entry: the VAT moves from the revenue account to the tax's VAT account
  (else the default 451).
- What finalizing posted is stored on the line (`margin_vat`,
  `margin_base`, `margin_purchase`); the return reads those, so grids and
  books always match.
- **Credit note of an invoice** (art. 77 §1 WBTW): the VAT taken back is
  the difference against the credited sale. A price reduction lowers the
  margin by its amount: 100 off a sale of 1 500 bought at 1 000 takes back
  100 x 21/121 = 17.36; crediting the whole sale takes back exactly the VAT
  posted, also in steps, never more. Grid 00 is reduced in proportion to
  the price credited (1 000 x 100/1 500 = 66.67). A credit note without a
  credited invoice is worked out from its own lines and purchase price.
- **Export** (art. 39 WBTW): to a customer outside the EU (by VAT number,
  else address) no VAT on the margin; the price goes to grid 47 (credit
  note 49), nothing in 00. To another EU country the margin scheme stays
  taxed in Belgium (no intra-Community exemption for goods under the
  margin scheme): 00/03/54 as at home.
- Mention: "Levering onderworpen aan de bijzondere regeling van
  belastingheffing over de winstmarge. Btw niet aftrekbaar." (fr: "Livraison
  soumise au régime particulier d'imposition de la marge bénéficiaire. TVA
  non déductible."), source FPS Finance page on the margin scheme.
- Peppol: category E with exemption code VATEX-EU-F (Peppol VATEX code
  list, "margin scheme, second-hand goods"), always, whatever code the tax
  stores. One UBL VAT subtotal per category carries one code, so an invoice
  with margin lines and other E lines (art. 44, other exemptions) is refused
  at finalizing: make two invoices.

## Taxes are fixed once used

The supply kind, the rate and "rate applies" of a tax decide the grids.
Once a final sales or purchase document with recorded grids uses the tax
they cannot change (service message and DB trigger
`taxes_vat_facts_guard`), so recomputing grids can never move them away
from the books; create a new tax instead. A tax of a document still
without grids (not mapped) can be corrected, as before.

| Grid | What | Source |
|---|---|---|
| 00 | the purchase price of the goods sold; credit notes reduce it in proportion | Form 625: grid 00 holds, under the margin scheme, the goods sold at purchase price "for statistical purposes", per delivery or once a year |
| 03 | the base (margin minus VAT) | the margin is taxed at 21 % |
| 54 | the VAT on the margin | |
| 49 / 64 | base and VAT of a credit note | as other credit notes |
| 47 | export outside the EU (credit note 49) | art. 39 WBTW |

## Tests

- Pack unit tests with the legal reference in the name
  (`test_co_contractor_sale_art_20_kb1_grid_45`,
  `test_co_contractor_purchase_art_51_2_5_grids_87_56_59`,
  `test_import_paid_to_customs_grid_59`,
  `test_import_deferred_et_14000_grids_87_57_59`,
  `test_margin_scheme_art_58_4_grids_00_03_54`,
  `test_margin_without_rule_is_unmapped`), `vat_regimes::margin` tests.
- Golden file `backend/testing/golden/be/vat_grids_special.txt`; the
  existing `be/vat_grids.txt` is unchanged.
- DB test `vat_regimes_on_a_database`: UK purchase, declaration paid and
  deferred, co-contractor purchase and sale, margin sale, the return of the
  quarter with drill-down, Peppol code.
- DB test `vat_regimes_rules_on_a_database`: margin credit notes (partial
  and the rest), export and EU sale, mixed E lines refused, VATEX-EU-F
  forced, the tax's VAT account, frozen taxes, linking rules, duplicate
  MRN, supplier as payee, a pack without margin scheme.
- Frontend: `import_declarations/lib/form.test.ts`, the purchase price in
  `sales/lib/lines.test.ts`, the drill-down link in `vat_returns`.

## Open points for the accountant

1. The exact wording of the co-contractor mention (art. 20 par. 2 KB nr. 1):
   the text comes from secondary sources and is marked "to verify" in the
   pack.
2. Deferral without licence: since 2022 a general deferral regime was
   announced; the FPS page only describes the licence ET 14.000. Not built.
3. Grids 81-83 for an import: the supplier's invoice amount (built) or the
   customs base?
4. Margin scheme: only 21 % (the pack has one rate); the global method per
   period is not built. Grid 00 is reduced on credit notes in proportion
   to the price credited (a negative amount in 00 for that document);
   Form 625 does not say how credit notes affect 00: to confirm.
5. Corrections of a customs declaration (refund, post-clearance
   recovery): not built; a new declaration or a manual entry for now.
6. Import VAT is taken as 100 % deductible.
7. Margin scheme: the purchase price is typed per line; no stock-level
   tracking of the second-hand goods bought.
8. Margin scheme export: no VAT on the margin and the price in grid 47 for
   a customer outside the EU (art. 39 WBTW): to confirm. An EU customer
   stays under the Belgian margin scheme (00/03/54).
