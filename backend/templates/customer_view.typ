/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

#set page(
  header: grid(
    columns: (1fr, 1fr),
    align(left)[*#tr("Vevő")*],
    align(right)[https://obvia.hu],
  ),
  numbering: "1/1",
)

#let row(label, value) = ([*#label*], [#value])

#let field(obj, key, default: "-") = {
  let value = obj.at(key, default: none)
  if value == none or value == "" { default } else { value }
}

#let customers = json(bytes(sys.inputs.at("payload", default: "[]")))

#set table(
  fill: (_, y) => if calc.odd(y) { rgb("F2F2F2") },
  stroke: none,
  inset: 8pt,
)

#for customer in customers [
  #v(0.5cm)

  #align(center)[
    #text(size: 16pt, weight: "bold")[#tr("Vevő adatai")]
  ]

  #v(0.5cm)

  #table(
    columns: (1fr, 2fr),
    table.header([*#tr("Mező")*], [*#tr("Érték")*]),

    ..row(tr("Azonosító"), field(customer, "id")),
    ..row(tr("Név"), field(customer, "name")),
    ..row(tr("Típus"), field(customer, "customer_type")),
    ..row(tr("Kapcsolattartó neve"), field(customer, "contact_name")),
    ..row(tr("E-mail cím"), field(customer, "email")),
    ..row(tr("Telefonszám"), field(customer, "phone_number")),
    ..row(tr("Adószám"), field(customer, "vat_number")),
    ..row(tr("Státusz"), field(customer, "status")),
    ..row(tr("Létrehozta"), field(customer, "created_by")),
    ..row(tr("Létrehozva"), field(customer, "created_at")),
    ..row(tr("Frissítve"), field(customer, "updated_at")),
  )

  #pagebreak(weak: true)
]
