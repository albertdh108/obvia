# NBB taxonomy and Arelle (annual accounts)

The annual account (`/api/annual_accounts`, docs/year-end.md, section 9d) is
filed with the Central Balance Sheet Office (CBSO) of the National Bank of
Belgium as an XBRL file. The taxonomy itself is not in this repository; the
data derived from it is (owner, 11 Dec 2026), with the note "Derived from
the CBSO taxonomy 26.0.15, source: National Bank of Belgium" in each file:

| File (in `src/tenant/annual_accounts/packs/be/`) | Made by | Content |
|---|---|---|
| `m87-f.json`, `m81-f.json`, `m07-f.json`, `m01-f.json` | `taxonomy.py`, model mode | per model every table cell: rubric code, XBRL metric, dimensions, period, labels nl/fr/de/en |
| `lists.json` | `taxonomy.py --lists` | legal forms, courts, functions of directors, countries, Belgian postcodes |
| `mapping.json` | by hand | MAR accounts to rubric codes (not derived from the taxonomy) |

The taxonomy is needed only to regenerate these files and for the test
`xbrl_files_pass_arelle_with_the_taxonomy`, which checks generated filings
with Arelle.

## 1. The taxonomy

1. Download version 26.0.15 from the website of the NBB (Central Balance
   Sheet Office, "XBRL taxonomy"): the file `nbb-cbso-26.0.15.zip`, a
   taxonomy package.
2. Keep the zip outside the repository, e.g. `~/nbb-taxonomie/`. It does not
   need to be unpacked.

## 2. Arelle in a container

```sh
docker build -t obvia-arelle backend/testing/nbb/arelle
```

Check one file by hand (offline, against the package):

```sh
docker run --rm -v ~/nbb-taxonomie:/tax:ro -v "$PWD":/data obvia-arelle \
  --internetConnectivity offline --packages /tax/nbb-cbso-26.0.15.zip \
  --file /data/annual-account.xbrl --validate --formula run \
  --logFile /data/annual-account.log
```

Add `--logFormat "[%(levelname)s] [%(messageCode)s] %(message)s"` to get
the level at the start of each line: `[ERROR]` and `[CRITICAL]` are errors,
`[WARNING]` warnings. The CBSO's own rules (formula assertions, codes such
as `va_03.02.0_0003`) are errors too; the message code alone does not tell
the level.

## 3. Regenerate the pack data

```sh
for m in m87-f m81-f m07-f m01-f; do
  python3 -I backend/testing/nbb/taxonomy.py ~/nbb-taxonomie/nbb-cbso-26.0.15.zip \
    $m backend/src/tenant/annual_accounts/packs/be/$m.json
done
python3 -I backend/testing/nbb/taxonomy.py ~/nbb-taxonomie/nbb-cbso-26.0.15.zip \
  --lists backend/src/tenant/annual_accounts/packs/be/lists.json
```

Commit the regenerated files in a commit of their own.

The tool reads the table linkbases (`fws/26.0/sect/*-rend.xml` and
`*-lab.xml`), crosses rows and columns, writes an instance with every cell
and lets Arelle reject the dimensionally invalid ones (a movement of the
year has no "previous year" column, for example). It takes about 20 seconds
per model. `--no-arelle` skips that step.

The identification sections (s.01, s.02: name, address, directors) have no
rubric codes; their concepts and dimensions are written by hand in
`src/tenant/annual_accounts/xbrl.rs`.

A new taxonomy version (yearly) changes the schema reference and may change
cells: regenerate, update `TAXONOMY` in `taxonomy.py` and in
`src/tenant/annual_accounts/pack.rs`, and rerun the tests.

## 4. The validation test

```sh
OBVIA_NBB_TAXONOMY_DIR=~/nbb-taxonomie cargo test annual_accounts::tests::xbrl
```

Without the variable the test passes without checking. With it, the test
writes a sample filing per model (all four) to a temporary folder, runs the
`obvia-arelle` container on it with `--formula run`, prints errors and
warnings, and fails on an error in any model.

`OBVIA_NBB_KEEP_DIR=<folder>` keeps each generated filing and its Arelle log
in that folder, to look at or to upload by hand in the filing application.

Result on 11 Dec 2026 (taxonomy 26.0.15):

| Model | Errors | Warnings |
|---|---|---|
| m87-f | 0 | 0 |
| m81-f | 0 | 0 |
| m07-f | 0 | 0 |
| m01-f | 0 | 0 |

The package also holds the models of earlier framework versions
(`fws/19.5`, `23.0`, `25.0`); `taxonomy.py` takes the one of the version of
`TAXONOMY` (`fws/26.0`) and stops when it is not exactly one file. Until
11 Dec 2026 it took the first match, which gave m07-f and m01-f of 19.5
(equity 131/1310 instead of 130/1 and 1100/10).

A real filing with a fiscal year still running (or test data in the
future) gets the CBSO's error that the period starts in the future; that
one is expected.
