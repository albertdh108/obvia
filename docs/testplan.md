# Testplan voor de eigenaar

Afgesproken op 4 december 2026: de eigenaar test pas als alle code af is.
Tot dan test de bouwer elke sectie zelf (automatische testen, nalezing,
browsertest). Dit plan volgt de secties; vink af wat werkt en noteer wat
niet klopt (scherm, stap, wat u zag).

Gebruik een proefbedrijf, nooit echte klantgegevens.

## Voorbereiding

| Stap | |
|---|---|
| Account Recommand met playground en API-sleutel | nodig voor sectie 7 |
| Een CODA-bestand van elke bank die u gebruikt | nodig voor sectie 6 (proefbedrijf, geen echte gegevens inlezen in een gedeeld systeem) |
| Een mailaccount voor het versturen | nodig voor facturen per mail |

## 1. Taal

- [ ] Taal wisselen onderaan het menu: alle schermen in het Nederlands, Frans, Engels.
- [ ] Een foutmelding (bv. verplicht veld leeg) verschijnt in de gekozen taal.

## 2. Belgische basis

- [ ] Klant aanmaken als particuliere en als zakelijke klant; Belgisch adres (straat, huisnummer, bus).
- [ ] Een fout btw-nummer wordt geweigerd; een KBO-nummer zonder BE krijgt BE.
- [ ] Btw-tarieven 21 %, 12 %, 6 %, 0 % en intracommunautair aanmaken.

## 3. Boekhouding

- [ ] Rekeningschema (MAR) aanwezig; een rekening opzoeken op nummer.
- [ ] Boekjaar, dagboeken VER, AAN, DIV, bankdagboek met IBAN.
- [ ] Een diverse boeking maken, boeken; daarna kan ze niet meer gewijzigd worden.
- [ ] Proef- en saldibalans en grootboekkaart kloppen met de boekingen.

## 4. Verkoop

- [ ] Offerte maken, omzetten naar factuur.
- [ ] Factuur aan een particulier: prijzen incl. btw getoond; aan een bedrijf excl. btw.
- [ ] Korting in procent en als bedrag.
- [ ] Definitief maken: nummer 2027/00001, gestructureerde mededeling, boeking in VER.
- [ ] PDF bekijken: in de taal van de klant, alle wettelijke vermeldingen.
- [ ] Creditnota op een factuur; niet hoger dan de factuur.
- [ ] Een datum vóór de vorige factuur wordt geweigerd.

## 5. Aankoop

- [ ] Leverancier met standaard kostenrekening.
- [ ] Aankoopfactuur met PDF-bijlage, regels aan verschillende tarieven, aftrekbaar percentage.
- [ ] EU-leverancier: btw verlegd, boeking 411 en 451.
- [ ] Creditnota van een leverancier.

## 6. Bank

- [ ] CODA-bestand inlezen; begin- en eindsaldo kloppen met het uittreksel.
- [ ] Betaling met gestructureerde mededeling wordt automatisch afgestemd.
- [ ] Betaling aan een leverancier en bankkosten met de hand afstemmen.
- [ ] Uittreksel boeken; facturen staan op "Betaald" met open bedrag 0.
- [ ] Hetzelfde bestand opnieuw inlezen wordt geweigerd met een duidelijke reden.

## 7. Peppol (playground van Recommand)

- [ ] Instellingen: bedrijf registreren, Peppol aanzetten.
- [ ] Zakelijke klant nakijken: staat op Peppol ja/nee.
- [ ] Factuur definitief maken met "Verzenden via Peppol": status wordt verzonden en daarna afgeleverd.
- [ ] Een factuur ontvangen in de playground: wordt een concept-aankoopfactuur met PDF.
- [ ] Een factuur van een onbekende leverancier: leverancier wordt aangemaakt.

## 8. Btw-aangifte en listings

- [ ] Instellingen > Facturatie: aangifte per maand of per kwartaal, rekeningen 4512 en 4112.
- [ ] Nieuwe aangifte: de roosters kloppen met de facturen en aankoopfacturen van de periode.
- [ ] Op een rooster klikken: de juiste boekingen verschijnen.
- [ ] Rooster 61 of 62 invullen en opslaan: rooster 71 of 72 past zich aan.
- [ ] XML downloaden en (met de boekhouder) in Intervat opladen: geen fouten.
- [ ] Afsluiten: vereffeningsboeking in DIV naar 4512 of 4112; daarna kan niets meer geboekt worden in die periode.
- [ ] Aankoopfactuur met een datum in een afgesloten periode: wordt geboekt op de eerste open dag en telt mee in de volgende aangifte.
- [ ] Klantenlisting van een jaar: klanten boven 250 euro, XML downloaden.
- [ ] Intracommunautaire opgave van een kwartaal: EU-klanten, XML downloaden.

## 9. Jaarafsluiting, beginbalans, 281.50 en jaarrekening

- [ ] Beginbalans van het eerste jaar opladen (CSV): fouten per regel, de balans moet sluiten, openstaande posten per klant en leverancier.
- [ ] Een openstaande post uit de beginbalans koppelen aan een bankregel.
- [ ] Boekjaren > afsluiten: voorbeeld van de resultaatverwerking en de openingsboeking nakijken, dan afsluiten.
- [ ] Na het afsluiten: openingsboeking in dagboek OPE van het volgende jaar; in het oude jaar kan niets meer geboekt worden.
- [ ] Leverancier aanvinken voor fiche 281.50 en per kostenrekening het vak kiezen (2060-2063).
- [ ] Fiches 281.50 van een jaar: alleen leveranciers boven 250 euro betaald in dat jaar; JSONL-bestand downloaden en in Belcotax-on-web opladen (testomgeving).
- [ ] Jaarrekening: model kiezen (micro of verkort, met of zonder kapitaal), invulvakken invullen, bewaren.
- [ ] Balans en resultatenrekening kloppen met de proefbalans; de balans sluit.
- [ ] PDF downloaden en nakijken; XBRL-bestand downloaden en (met de boekhouder) in de neerleggingstoepassing van de Nationale Bank laden: geen fouten.
- [ ] Twee bankrekeningen, één in het rood: de rekening in het rood staat bij de schulden (430/8), niet verrekend met de andere.

## Vragen voor de boekhouder

Nog te beantwoorden (sectie 8, 10 dec 2026; sectie 9, 11 dec 2026). Uitleg in het Engels: `vat-return.md`, "Open questions".

| Nr | Vraag | Nu in Obvia |
|---|---|---|
| 1 | Creditnota met verlegde btw: in welke roosters? | verschuldigde btw in 64, afgetrokken btw in 63 |
| 2 | Moeten bankuittreksels in een afgesloten btw-periode geweigerd worden? | geweigerd |
| 3 | Noord-Ierland (XI): diensten ook als EU behandelen? | goederen en diensten als EU |
| 4 | Klanten met alleen vrijgestelde verkopen (art. 44): uit de klantenlisting laten? | staan erin; Obvia kan dit niet weten |
| 5 | Ontvangen creditnota's in rooster 85: met de niet-aftrekbare btw erbij, zoals 81-83? | met de niet-aftrekbare btw |
| 6 | Concepten in de periode bij het afsluiten: waarschuwen of weigeren? | geen controle |
| 7 | Fiche 281.50: telt niet-aftrekbare btw mee in het bedrag? | niet meegeteld |
| 8 | Fiche 281.50: factuur gedateerd in het volgende jaar maar al betaald dit jaar | telt in geen van beide jaren |
| 9 | Fiche 281.50: contante betalingen en betaalde openstaande posten uit de beginbalans | tellen niet mee |
| 10 | Jaarrekening: vakje "nazicht door een externe accountant" aanvinken voor LPI? | niet ingevuld |
| 11 | Jaarrekening: schulden met meer dan een jaar looptijd of met zekerheden (8912/8913) | worden getypt, niet uit de boekhouding gehaald |
| 12 | Winstdeelname van werknemers (696): op 473 of op 45x? | 473 |
| 13 | Afsluiten terwijl btw-aangiftes van het jaar nog open zijn: waarschuwen of weigeren? | waarschuwen |
| 14 | Bewaartermijn: 7 jaar voor de boekhouding en 10 jaar voor facturen (btw, sinds 2023)? | afgedwongen sinds 26 dec 2026: 10 jaar voor beide (WIB 92 art. 315, WBTW art. 60 §3; het WER vraagt 7), vanaf 1 januari na het boekjaar of de factuurdatum; een bedrijf wordt niet eerder verwijderd (beslissing 35, voorgesteld) |
