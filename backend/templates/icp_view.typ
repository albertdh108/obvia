/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */
// The Dutch ICP listing (opgaaf ICP), per customer VAT number in whole
// euros, to type over, with its check against rubriek 3b.
#let labels = json(bytes(sys.inputs.at("labels", default: "{}")))
#let tr(text) = labels.at(text, default: text)
#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#set page(paper: "a4", flipped: true, margin: (x: 1.5cm, y: 1.5cm), numbering: "1/1")
#set text(size: 10pt)

#text(size: 16pt, weight: "bold")[#tr("Közösségi ügyletek listája (ICP)")] \
#text(size: 12pt)[#doc.company]

#v(0.3cm)
#table(
  columns: (auto, 1fr),
  stroke: none,
  inset: 3pt,
  [#tr("Adószám")], [#doc.vat_number],
  [#tr("Időszak")], [#doc.period],
  [#tr("Beadási határidő")], [#doc.deadline],
)
#text(size: 8pt)[#tr("Egész euróban, a legközelebbi euróra kerekítve")]

#v(0.3cm)
#table(
  columns: (3em, 9em, 1fr, 9em, 9em, 9em),
  stroke: (x, y) => if y == 0 { (bottom: 0.5pt) } else { none },
  inset: 4pt,
  align: (left, left, left, right, right, right),
  [*#tr("Ország")*], [*#tr("Adószám")*], [*#tr("Ügyfél")*],
  [*#tr("Áruk")*], [*#tr("Szolgáltatások")*], [*#tr("ABC-szállítások")*],
  ..doc.rows.map(r => {
    let name = if r.problem == "" { r.name } else [#r.name \ #text(size: 8pt, fill: red)[#tr(r.problem)]]
    (r.country, r.vat_number, name, r.goods, r.services, r.triangular)
  }).flatten(),
)

#v(0.3cm)
#table(
  columns: (1fr, 7em),
  stroke: none,
  inset: 4pt,
  align: (left, right),
  [*#tr("Összesen")*], [*#doc.total*],
  [#tr("3b. rovat az áfabevallásban")], [#doc.return_3b],
  [*#tr("Eltérés")*], [*#doc.difference*],
)
