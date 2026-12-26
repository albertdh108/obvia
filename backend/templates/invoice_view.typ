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
    #if field(seller, "phone_number") != "" [#field(seller, "phone_number") \ ]
    #if field(seller, "website") != "" [#field(seller, "website")]
  ],
  align(right)[
    #text(size: 18pt, weight: "bold")[#if doc.kind == "credit_note" [#tr("Jóváírás")] else [#tr("Számla")]]
    #if doc.draft [ \ #text(fill: red, weight: "bold")[#tr("Piszkozat")]]
  ],
)

#v(0.8cm)

#grid(
  columns: (1fr, 1fr),
  [
    #text(weight: "bold")[#tr("Ügyfél")] \
    #field(customer, "name") \
    #if field(customer, "contact_name") != "" [#field(customer, "contact_name") \ ]
    #field(customer, "address") \
    #if field(customer, "vat_number") != "" [#tr("Adószám"): #field(customer, "vat_number")]
  ],
  align(right)[
    #table(
      columns: (auto, auto),
      stroke: none,
      inset: 3pt,
      align: (left, right),
      [#tr("Szám")], [#if doc.draft [-] else [#doc.number]],
      [#tr("Dátum")], [#doc.date],
      ..if doc.kind == "invoice" { ([#tr("Fizetési határidő")], [#doc.second_date]) } else { () },
      ..if doc.credited_number != "" { ([#tr("Jóváírt számla")], [#doc.credited_number]) } else { () },
    )
  ],
)

#v(0.6cm)

#table(
  columns: (1fr, auto, auto, auto, auto, auto),
  stroke: none,
  inset: 5pt,
  fill: (_, y) => if y == 0 { rgb("E6E6E6") } else if calc.even(y) { rgb("F7F7F7") },
  align: (left, right, right, right, right, right),
  table.header(
    [*#tr("Leírás")*], [*#tr("Mennyiség")*], [*#tr("Egységár")*], [*#tr("Kedvezmény")*],
    [*#tr("ÁFA")*], [*#tr("Összeg")*],
  ),
  ..doc.lines.map(l => (
    l.description, l.quantity, l.unit_price, l.discount, l.vat_rate, l.amount,
  )).flatten(),
)
#text(size: 8pt, style: "italic")[
  #if doc.incl_vat [#tr("Az árak ÁFA-t tartalmaznak")] else [#tr("Az árak ÁFA nélkül értendők")]
]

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
      ..doc.vat_breakdown.map(v => (
        if v.label != "" { v.label } else { v.rate }, v.base, v.vat,
      )).flatten(),
    )
    #for v in doc.vat_breakdown [
      #if v.legal_text != "" [#text(size: 8pt)[#v.legal_text] \ ]
    ]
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
      [*#if doc.kind == "invoice" [#tr("Fizetendő")] else [#tr("Összesen")]*], [*#doc.total*],
    )
  ],
)

#let cur = doc.at("currency", default: none)
#if cur != none [
  #v(0.3cm)
  #table(
    columns: (auto, auto),
    stroke: none,
    inset: 3pt,
    align: (left, right),
    [#tr("Pénznem")], [#cur.code],
    [#tr("Árfolyam")], [#cur.rate #if cur.rate_date != "" [(#cur.rate_date)]],
    ..if cur.total_company != "" {
      (
        [#tr("Nettó összesen") (#cur.company_code)], [#cur.total_net_company],
        [#tr("ÁFA összesen") (#cur.company_code)], [*#cur.total_vat_company*],
        [#tr("Összesen") (#cur.company_code)], [#cur.total_company],
      )
    } else { () },
  )
]

#if doc.kind == "invoice" and (field(seller, "iban") != "" or doc.structured_reference != "") [
  #v(0.6cm)
  #table(
    columns: (auto, 1fr),
    stroke: none,
    inset: 3pt,
    ..if field(seller, "iban") != "" {
      ([#tr("Bankszámla")], [#field(seller, "iban") #if field(seller, "bic") != "" [(BIC #field(seller, "bic"))]])
    } else { () },
    ..if doc.structured_reference != "" {
      ([#tr("Közlemény")], [*#doc.structured_reference*])
    } else { () },
  )
]

#if doc.notes != "" [
  #v(0.4cm)
  #text(weight: "bold")[#tr("Megjegyzés")] \
  #doc.notes
]
