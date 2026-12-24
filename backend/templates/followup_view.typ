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

// The follow-up report of a customer (payment reminder), in the
// customer's language: the payload is `PrintFollowup` (tenant::followup::report).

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
    #text(size: 16pt, weight: "bold")[#doc.title] \
    #tr("Dátum"): #doc.date
  ],
)

#v(0.8cm)

#text(weight: "bold")[#tr("Ügyfél")] \
#field(customer, "name") \
#if field(customer, "contact_name") != "" [#field(customer, "contact_name") \ ]
#field(customer, "address") \
#if field(customer, "vat_number") != "" [#tr("Adószám"): #field(customer, "vat_number")]

#v(0.6cm)

#doc.text

#v(0.4cm)

#table(
  columns: if doc.with_charges { (auto, auto, auto, auto, auto, auto, auto, 1fr) } else { (auto, auto, auto, auto, auto, 1fr) },
  stroke: none,
  inset: 4pt,
  fill: (_, y) => if y == 0 { rgb("E6E6E6") } else if calc.even(y) { rgb("F7F7F7") },
  align: if doc.with_charges { (left, left, right, right, right, right, right, left) } else { (left, left, right, right, right, left) },
  table.header(
    [*#tr("Szám")*], [*#tr("Fizetési határidő")*], [*#tr("Késedelmes napok")*],
    [*#tr("Összeg")*], [*#tr("Nyitott összeg")*],
    ..if doc.with_charges { ([*#tr("Késedelmi kamat")*], [*#tr("Kártérítés")*]) } else { () },
    [*#tr("Közlemény")*],
  ),
  ..doc.items.map(i => (
    i.number, i.due_date, i.days, i.amount, i.open_amount,
    ..if doc.with_charges { (i.interest, i.indemnity) } else { () },
    i.reference,
  )).flatten(),
)

#if doc.with_charges [
  #for i in doc.items [
    #if i.interest_note != "" [#text(size: 8pt)[#i.number: #tr("Késedelmi kamat") #i.interest_note] \ ]
  ]
]

#if doc.at("credits", default: ()).len() > 0 [
  #v(0.3cm)
  #text(weight: "bold")[#tr("Javára szóló összegek")]
  #table(
    columns: (auto, auto, auto, 1fr),
    stroke: none,
    inset: 4pt,
    align: (left, left, left, right),
    ..doc.credits.map(c => (c.kind, c.number, c.date, [-#c.amount])).flatten(),
  )
]

#v(0.3cm)

#align(right)[
  #table(
    columns: (auto, auto),
    stroke: none,
    inset: 4pt,
    align: (left, right),
    [#tr("Nyitott összeg")], [#doc.total_open],
    ..if doc.with_charges {
      ([#tr("Késedelmi kamat")], [#doc.total_interest], [#tr("Kártérítés")], [#doc.total_indemnity])
    } else { () },
    ..if doc.at("credits", default: ()).len() > 0 {
      ([#tr("Javára szóló összegek")], [-#doc.total_credits])
    } else { () },
    table.hline(),
    [*#tr("Fizetendő")*], [*#doc.total* EUR],
  )
]

#v(0.4cm)

#if field(seller, "iban") != "" [
  #table(
    columns: (auto, 1fr),
    stroke: none,
    inset: 3pt,
    [#tr("Bankszámla")], [#field(seller, "iban") #if field(seller, "bic") != "" [(BIC #field(seller, "bic"))]],
  )
]
#doc.pay_note

#for note in doc.notes [
  #v(0.2cm)
  #text(size: 8.5pt)[#note]
]
