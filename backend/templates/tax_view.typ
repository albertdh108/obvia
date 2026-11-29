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
    align(left)[*#tr("Adó")*],
    align(right)[https://obvia.hu],
  ),
  numbering: "1/1",
)

#let row(label, value) = ([*#label*], [#value])

#let field(obj, key, default: "-") = {
  let value = obj.at(key, default: none)
  if value == none or value == "" { default } else { value }
}

#let taxes = json(bytes(sys.inputs.at("payload", default: "[]")))

#set table(
  fill: (_, y) => if calc.odd(y) { rgb("F2F2F2") },
  stroke: none,
  inset: 8pt,
)

#for tax in taxes [
  #v(0.5cm)

  #align(center)[
    #text(size: 16pt, weight: "bold")[#tr("Adó adatai")]
  ]

  #v(0.5cm)

  #table(
    columns: (1fr, 2fr),
    table.header([*#tr("Mező")*], [*#tr("Érték")*]),

    ..row(tr("Azonosító"), field(tax, "id")),
    ..row(tr("Adókulcs (%)"), field(tax, "rate")),
    ..row(tr("Leírás"), field(tax, "description")),
    ..row(tr("Ország"), field(tax, "country")),
    ..row(tr("Adó kategória"), field(tax, "tax_category")),
    ..row(tr("Jogi szöveg"), field(tax, "legal_text")),
    ..row(tr("Jelentési kód (NAV)"), field(tax, "reporting_code")),
    ..row(tr("Státusz"), field(tax, "status")),
    ..row(tr("Létrehozta"), field(tax, "created_by")),
    ..row(tr("Létrehozva"), field(tax, "created_at")),
    ..row(tr("Frissítve"), field(tax, "updated_at")),
  )

  #pagebreak(weak: true)
]
