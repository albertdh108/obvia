# Intervat XSDs

The XML files of the VAT return and listings are checked against the
official XSDs of the FPS Finance in `src/tenant/vat_return/xml.rs`
(`test_xml_validates_against_the_official_xsds`). The XSDs are not kept in
git: the FPS Finance publishes them without a licence that allows
redistribution.

To run the check, download from
https://financien.belgium.be/nl/E-services/Intervat/technische-documentatie
the current zips (NewTVA-in_v0_9, NewLK-in_v0_9, NewICO-in_v0_9,
IntervatInputCommon_v0_9, IntervatIsoTypes_v0_9, commontypes_v1, isotypes_v1),
unpack all `.xsd` files into one folder (rename `commontypes_v1 (1).xsd` and
`isotypes_v1 (1).xsd` to `commontypes_v1.xsd` and `isotypes_v1.xsd`) and run

    OBVIA_INTERVAT_XSD_DIR=/path/to/folder cargo test xsds

Needs `java` (the JDK validator in `XsdValidate.java`) or `xmllint`.

## SEPA credit transfer (pain.001.001.09)

`src/tenant/payments/pain001.rs` (`validates_against_the_official_xsd`)
checks the generated file against the ISO 20022 schema. It is not kept in
git (the ISO 20022 terms allow its use; redistribution is not stated).
Download it from iso20022.org and run

    curl -fsSL -o /tmp/pain.001.001.09.xsd \
      https://www.iso20022.org/sites/default/files/documents/messages/pain/schemas/pain.001.001.09.xsd
    OBVIA_PAIN001_XSD=/tmp/pain.001.001.09.xsd cargo test pain001

CI does the same with a SHA-256 check (`.github/workflows/ci.yml`).
