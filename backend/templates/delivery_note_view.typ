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

#let field(obj, key) = {
  let value = obj.at(key, default: none)
  if value == none { "" } else { value }
}

#set page(paper: "a4", margin: (x: 2cm, y: 2cm), numbering: "1/1")
#set text(size: 9.5pt)

#let seller = doc.seller
#let customer = doc.customer

#grid(
  columns: (1fr, 1fr),
  align(left)[
    #text(size: 13pt, weight: "bold")[#field(seller, "name")] \
    #field(seller, "address") \
    #if field(seller, "vat_number") != "" [#tr("Adószám"): #field(seller, "vat_number") \ ]
    #if field(seller, "email") != "" [#field(seller, "email") \ ]
    #if field(seller, "phone_number") != "" [#field(seller, "phone_number")]
  ],
  align(right)[
    #text(size: 18pt, weight: "bold")[#tr("Szállítólevél")]
    #if doc.draft [ \ #text(fill: red, weight: "bold")[#tr("Piszkozat")]]
    #if doc.cancelled [ \ #text(fill: red, weight: "bold")[#tr("Sztornózva")]]
  ],
)

#v(0.8cm)

#grid(
  columns: (1fr, 1fr),
  [
    #text(weight: "bold")[#tr("Szállítási cím")] \
    #field(customer, "name") \
    #if field(customer, "contact_name") != "" [#field(customer, "contact_name") \ ]
    #field(customer, "address")
  ],
  align(right)[
    #table(
      columns: (auto, auto),
      stroke: none,
      inset: 3pt,
      align: (left, right),
      [#tr("Szám")], [#if doc.draft [-] else [#doc.number]],
      [#tr("Dátum")], [#doc.date],
      [#tr("Rendelés")], [#doc.order_number],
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
  table.header(
    [*#tr("Leírás")*], [*#tr("Rendelt")*], [*#tr("Szállított")*],
  ),
  ..doc.lines.map(l => (l.description, l.ordered, l.quantity)).flatten(),
)

#if doc.notes != "" [
  #v(0.4cm)
  #text(weight: "bold")[#tr("Megjegyzés")] \
  #doc.notes
]

#v(1.5cm)

#grid(
  columns: (1fr, 1fr),
  column-gutter: 1cm,
  [
    #line(length: 100%, stroke: 0.5pt)
    #tr("Átvevő aláírása")
  ],
  [
    #line(length: 100%, stroke: 0.5pt)
    #tr("Dátum")
  ],
)
