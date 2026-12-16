# Golden files

Fixed copies of the Belgian and Hungarian output, made before the
country-pack refactor (phase A, step A0 in `docs/country-pack.md`). The
tests in `backend/src/tenant/golden_tests.rs` produce the same output from
fixed inputs (no database) and compare it byte for byte with these files.
During phase A every file here must stay the same.

| File | What |
|---|---|
| `be/addresses.txt`, `hu/addresses.txt` | address one-liners in nl, fr, en, hu (plain and with country name) and the parts kept for Peppol |
| `be/invoice.print.json`, `be/credit_note.print.json`, `hu/invoice.print.json` | the input of the PDF template |
| `be/invoice.pdf.txt`, `be/credit_note.pdf.txt`, `hu/invoice.pdf.txt` | the text of the rendered PDF (needs `typst` on the path, like the other PDF tests) |
| `be/invoice.ubl.xml`, `be/credit_note.ubl.xml` | Peppol BIS 3.0 UBL |
| `nl/invoice.ubl.xml`, `nl/credit_note.ubl.xml` | Peppol BIS 3.0 UBL of the Dutch pack (step D6): KvK 0106, OIN 0190 (B2G), RF reference; written with the unfinished packs on |
| `be/coda_import.txt` | the CODA test files as read, field by field; written with the code before camt.053 (D7) and unchanged by it |
| `be/vat_grids.txt` | the VAT return grids of the Belgian pack for every category, region and kind of supply, sales and purchases |
| `be/vat_return_q1.xml`, `be/vat_return_month.xml` | Intervat VAT return |
| `be/client_listing.xml`, `be/intra_listing.xml` | client listing, intra-Community listing |
| `be/fiches_28150_nl.jsonl`, `be/fiches_28150_fr.jsonl` | Belcotax-on-web file (fiches 281.50) |
| `be/annual_account_m87-f.xbrl` (and m81-f, m07-f, m01-f) | NBB annual account |

The files record what the code does today, including what may change later
on purpose. One example: until step A6 a Hungarian invoice also printed a
Belgian structured reference (OGM); since A6 (decision 12) it has none, and
`hu/invoice.*` was written again on purpose.

## Run

    cargo test golden

A difference fails the test with the file and the first differing line.

## Write them again on purpose

Only when a change is meant to alter the output (a law change, a fix):

    OBVIA_UPDATE_GOLDEN=1 cargo test golden
    git diff backend/testing/golden

Review the diff line by line, and say in the commit message why the output
changed.
