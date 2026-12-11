# NBB taxonomy and Arelle (annual accounts)

The annual account (`/api/annual_accounts`, docs/year-end.md, section 9d) is
filed with the Central Balance Sheet Office (CBSO) of the National Bank of
Belgium as an XBRL file. Two things here need the CBSO taxonomy, which is not
in this repository:

- `taxonomy.py` generates the country-pack data
  `src/tenant/annual_accounts/packs/be/<model>.json`: per model, every table
  cell with its rubric code, XBRL metric, dimensions and period.
- The test `generated_xbrl_passes_arelle` checks generated filings with Arelle.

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

Lines starting with `[xbrl`, `[xbrldie`, `[xbrldte`, `[xmlSchema`, `[err:`
or `[FileNotLoadable` are errors. `[message:...]` lines are the CBSO's own
rules (formula assertions); the level (`error` or `warning`) is in the line.

## 3. Regenerate the pack data

```sh
for m in m87-f m81-f m07-f m01-f; do
  python3 -I backend/testing/nbb/taxonomy.py ~/nbb-taxonomie/nbb-cbso-26.0.15.zip \
    $m backend/src/tenant/annual_accounts/packs/be/$m.json
done
```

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
writes a sample filing per model (micro and abbreviated, without capital)
to a temporary folder, runs the `obvia-arelle` container on it with
`--formula run` and fails on any error. Warnings are printed.
