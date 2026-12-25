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

// A receipt or a return to the vendor, without prices (the warehouse
// sees no purchase prices, decision 31).

#let labels = json(bytes(sys.inputs.at("labels", default: "{}")))
#let tr(text) = labels.at(text, default: text)
#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#let field(obj, key) = {
  let value = obj.at(key, default: none)
  if value == none { "" } else { value }
}

#set page(paper: "a4", margin: (x: 2cm, y: 2cm), numbering: "1/1")
#set text(size: 9.5pt)

#let buyer = doc.buyer
#let supplier = doc.supplier

#grid(
  columns: (1fr, 1fr),
  align(left)[
    #text(size: 13pt, weight: "bold")[#field(buyer, "name")] \
    #field(buyer, "address")
  ],
  align(right)[
    #text(size: 18pt, weight: "bold")[#if doc.kind == "return" [#tr("Visszaküldés")] else [#tr("Bevételezés")]]
    #if doc.ready [ \ #text(fill: red, weight: "bold")[#tr("Piszkozat")]]
  ],
)

#v(0.8cm)

#grid(
  columns: (1fr, 1fr),
  [
    #text(weight: "bold")[#tr("Szállító")] \
    #field(supplier, "name") \
    #field(supplier, "address")
  ],
  align(right)[
    #table(
      columns: (auto, auto),
      stroke: none,
      inset: 3pt,
      align: (left, right),
      [#tr("Szám")], [#if doc.ready [-] else [#doc.number]],
      [#tr("Dátum")], [#doc.date],
      [#tr("Beszerzési rendelés")], [#doc.order_number],
      [#tr("Raktár")], [#doc.warehouse],
    )
  ],
)

#v(0.6cm)

#table(
  columns: (1fr, auto, auto),
  stroke: none,
  inset: 5pt,
  fill: (_, y) => if y == 0 { rgb("E6E6E6") } else if calc.even(y) { rgb("F7F7F7") },
  align: (left, right, right),
  table.header([*#tr("Leírás")*], [*#tr("Rendelt")*], [*#tr("Mennyiség")*]),
  ..doc.lines.map(l => (l.description, l.ordered, l.quantity)).flatten(),
)

#if doc.notes != "" [
  #v(0.4cm)
  #text(weight: "bold")[#tr("Megjegyzés")] \
  #doc.notes
]
