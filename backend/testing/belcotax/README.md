# Belcotax-on-web schemas (fiches 281.50)

The JSON Lines file of the fiches 281.50 (`GET /api/fiches_28150/jsonl`) is
checked against the JSON schemas of the FPS Finance. They are not in this
repository: they belong to the FPS Finance and are still pre-production
(October 2026). Fetch them yourself:

1. Download the zip:
   <https://financien.belgium.be/sites/default/files/downloads/161-schemas-preproduction-bow.zip>
   The brochure that explains the fields and rules is
   <https://financien.belgium.be/sites/default/files/downloads/161-brochure-preopening-belcotax-on-web.pdf>.
2. Unpack it outside the repository, e.g. `~/belcotax/schemas`. The folder
   must contain `resources/` (contact, organisation, person) and `fiches/`
   (`fiche_2026_50_2_nl.json` and the others).
3. Run the test with the folder:

   ```sh
   OBVIA_BELCOTAX_SCHEMA_DIR=~/belcotax/schemas cargo test fiches_28150
   ```

Without the variable the test `the_file_follows_the_belcotax_schemas` passes
without checking anything. With it, every line of a sample file (a person,
a Belgian company, a foreign company, a person without national register
number; Dutch and French) must validate against the schema named by its
`$s`. The schemas name their own meta-schemas (`https://belcotax.be/...`),
which are not online; the test drops `$schema` and checks with JSON Schema
2020-12.

When the FPS publishes the final schemas (the new Belcotax-on-web opens in
February 2027), download them again and rerun the test. A new fiche version
changes `$s` (`urn:f:d:<year>:50:<version>`): see `FICHE_SCHEMA_VERSION` in
`src/tenant/fiches_28150/rules.rs`.
