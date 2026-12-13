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
// The VAT return of a pack with a form layout (the Netherlands), in the
// order of the form and in whole euros, to type over.
#let labels = json(bytes(sys.inputs.at("labels", default: "{}")))
#let tr(text) = labels.at(text, default: text)
#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#set page(paper: "a4", margin: (x: 1.8cm, y: 1.8cm), numbering: "1/1")
#set text(size: 10pt)

#text(size: 16pt, weight: "bold")[#tr("Áfabevallás")] \
#text(size: 12pt)[#doc.company]
#if doc.draft [ \ #text(fill: red, weight: "bold")[#tr("Tervezet")]]

#v(0.3cm)
#table(
  columns: (auto, 1fr),
  stroke: none,
  inset: 3pt,
  [#tr("Adószám")], [#doc.vat_number],
  [#tr("Időszak")], [#doc.period],
)
#text(size: 8pt)[#tr("Egész euróban, az adózó javára kerekítve")]

#for section in doc.sections [
  #v(0.3cm)
  #text(weight: "bold")[#section.title]
  #table(
    columns: (2.2em, 1fr, 7em, 7em),
    stroke: (x, y) => if y == 0 { (bottom: 0.5pt) } else { none },
    inset: 4pt,
    align: (left, left, right, right),
    [], [], [*#tr("Forgalom")*], [*#tr("ÁFA")*],
    ..section.rows.map(r => {
      let cell(t) = if r.computed { strong(t) } else { t }
      (cell(r.code), cell(r.label), cell(r.turnover), cell(r.vat))
    }).flatten(),
  )
]
