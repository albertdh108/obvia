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

// A request for quotation (no prices) or a purchase order, from the
// company to its supplier (docs/purchase-orders.md).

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
#let rfq = doc.kind == "rfq"

#grid(
  columns: (1fr, 1fr),
  align(left)[
    #text(size: 13pt, weight: "bold")[#field(buyer, "name")] \
    #field(buyer, "address") \
    #if field(buyer, "vat_number") != "" [#tr("Adószám"): #field(buyer, "vat_number") \ ]
    #if field(buyer, "email") != "" [#field(buyer, "email") \ ]
    #if field(buyer, "phone_number") != "" [#field(buyer, "phone_number") \ ]
    #if field(buyer, "website") != "" [#field(buyer, "website")]
  ],
  align(right)[
    #text(size: 18pt, weight: "bold")[#if rfq [#tr("Ajánlatkérés")] else [#tr("Beszerzési rendelés")]]
    #if doc.cancelled [ \ #text(fill: red, weight: "bold")[#tr("Törölve")]]
  ],
)

#v(0.8cm)

#grid(
  columns: (1fr, 1fr),
  [
    #text(weight: "bold")[#tr("Szállító")] \
    #field(supplier, "name") \
    #if field(supplier, "contact_name") != "" [#field(supplier, "contact_name") \ ]
    #field(supplier, "address") \
    #if field(supplier, "vat_number") != "" [#tr("Adószám"): #field(supplier, "vat_number")]
    #if doc.delivery_address != "" [
      #v(0.3cm)
      #text(weight: "bold")[#tr("Szállítási cím")] \
      #doc.delivery_address
    ]
  ],
  align(right)[
    #table(
      columns: (auto, auto),
      stroke: none,
      inset: 3pt,
      align: (left, right),
      [#tr("Szám")], [#doc.number],
      [#tr("Dátum")], [#doc.date],
      [#tr("Várható érkezés")], [#doc.planned_date],
      ..if doc.vendor_reference != "" { ([#tr("Szállítói hivatkozás")], [#doc.vendor_reference]) },
      ..if doc.payment_terms != "" { ([#tr("Fizetési határidő")], [#doc.payment_terms]) },
    )
  ],
)

#v(0.6cm)

#if rfq [
  #table(
    columns: (1fr, auto, auto),
    stroke: none,
    inset: 5pt,
    fill: (_, y) => if y == 0 { rgb("E6E6E6") } else if calc.even(y) { rgb("F7F7F7") },
    align: (left, right, right),
    table.header([*#tr("Leírás")*], [*#tr("Várható érkezés")*], [*#tr("Mennyiség")*]),
    ..doc.lines.map(l => (l.description, l.planned_date, l.quantity)).flatten(),
  )
] else [
  #table(
    columns: (1fr, auto, auto, auto, auto, auto, auto),
    stroke: none,
    inset: 5pt,
    fill: (_, y) => if y == 0 { rgb("E6E6E6") } else if calc.even(y) { rgb("F7F7F7") },
    align: (left, right, right, right, right, right, right),
    table.header(
      [*#tr("Leírás")*], [*#tr("Várható érkezés")*], [*#tr("Mennyiség")*], [*#tr("Egységár")*],
      [*#tr("Kedvezmény")*], [*#tr("ÁFA")*], [*#tr("Összeg")*],
    ),
    ..doc.lines.map(l => (
      l.description, l.planned_date, l.quantity, l.unit_price, l.discount, l.vat_rate, l.amount,
    )).flatten(),
  )
  #text(size: 8pt, style: "italic")[#tr("Az árak ÁFA nélkül értendők") (#doc.currency)]

  #v(0.4cm)

  #grid(
    columns: (1fr, auto),
    column-gutter: 1cm,
    [
      #table(
        columns: (1fr, auto, auto),
        stroke: none,
        inset: 4pt,
        align: (left, right, right),
        table.header([*#tr("ÁFA")*], [*#tr("Alap")*], [*#tr("ÁFA")*]),
        ..doc.vat_breakdown.map(v => (v.label, v.base, v.vat)).flatten(),
      )
    ],
    [
      #table(
        columns: (auto, auto),
        stroke: none,
        inset: 4pt,
        align: (left, right),
        [#tr("Nettó összesen")], [#doc.total_net],
        [#tr("ÁFA összesen")], [#doc.total_vat],
        table.hline(),
        [*#tr("Összesen")*], [*#doc.total*],
      )
    ],
  )
]

#if doc.notes != "" [
  #v(0.4cm)
  #text(weight: "bold")[#tr("Megjegyzés")] \
  #doc.notes
]
