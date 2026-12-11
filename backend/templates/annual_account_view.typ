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
#let labels = json(bytes(sys.inputs.at("labels", default: "{}")))
#let tr(text) = labels.at(text, default: text)
#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#set page(
  paper: "a4",
  margin: (x: 1.8cm, y: 1.8cm),
  numbering: "1/1",
  header: align(right)[#text(size: 8pt)[#doc.company · #doc.year · #doc.model]],
)
#set text(size: 9pt)

#align(center)[
  #text(size: 16pt, weight: "bold")[#doc.title] \
  #text(size: 12pt)[#doc.company] \
  #if doc.provisional [#text(fill: red, weight: "bold")[#tr("Ideiglenes")]]
]

#v(0.4cm)

#table(
  columns: (auto, 1fr),
  stroke: none,
  inset: 3pt,
  [#tr("Vállalkozásszám")], [#doc.enterprise_number],
  [#tr("Jogi forma")], [#doc.legal_form],
  [#tr("Cím")], [#doc.address],
  [#tr("Üzleti év")], [#doc.year],
  [#tr("Beszámolóminta")], [#doc.model],
)

#if doc.officers.len() > 0 [
  #v(0.3cm)
  #text(weight: "bold")[#tr("Vezető tisztségviselők")]
  #table(
    columns: (1fr, 1fr, auto),
    stroke: none,
    inset: 3pt,
    ..doc.officers.map(o => ([#o.name], [#o.function], [#o.mandate])).flatten(),
  )
]

#for t in doc.tables [
  #v(0.5cm)
  #block(breakable: true)[
    #text(size: 11pt, weight: "bold")[#t.title]
    #table(
      columns: (1fr, auto, ..t.columns.map(_ => 2.6cm)),
      stroke: (x, y) => if y == 0 { (bottom: 0.5pt) } else { none },
      inset: (x: 3pt, y: 2.5pt),
      align: (x, y) => if x >= 2 { right } else { left },
      fill: (_, y) => if y > 0 and calc.even(y) { rgb("F4F4F4") },
      table.header([], [#tr("Kód")], ..t.columns.map(c => text(size: 8pt, weight: "bold")[#c])),
      ..t.rows.map(r => {
        let weight = if r.bold { "bold" } else { "regular" }
        (
          pad(left: r.depth * 0.3cm)[#text(weight: weight)[#r.label]],
          text(size: 8pt)[#r.code],
          ..r.values.map(v => text(weight: weight)[#v]),
        )
      }).flatten(),
    )
  ]
]

#v(0.5cm)
#text(size: 7pt, fill: gray)[#tr("A rovatok és címkék forrása: a Nemzeti Bank CBSO-taxonómiája.")]
