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
    align(left)[*#tr("Raktárkészlet")*],
    align(right)[https://obvia.hu],
  ),
  numbering: "1/1",
)

#let row(label, value) = ([*#label*], [#value])

#let field(obj, key, default: "-") = {
  let value = obj.at(key, default: none)
  if value == none or value == "" { default } else { value }
}

#let inventory = json(bytes(sys.inputs.at("payload", default: "[]")))
#let product = inventory.product
#let warehouse = inventory.warehouse

#set table(
  fill: (_, y) => if calc.odd(y) { rgb("F2F2F2") },
  stroke: none,
  inset: 8pt,
)

#v(0.5cm)

#align(center)[
  #text(size: 16pt, weight: "bold")[#tr("Raktárkészlet adatai")]
]

#v(0.5cm)

#table(
  columns: (1fr, 2fr),
  table.header([*#tr("Mező")*], [*#tr("Érték")*]),

  ..row(tr("Azonosító"), field(inventory, "id")),
  ..row(tr("Termék"), field(product, "name")),
  ..row(tr("Raktár"), field(warehouse, "name")),
  ..row(tr("Készlet (raktáron)"), field(inventory, "quantity_on_hand")),
  ..row(tr("Foglalt"), field(inventory, "quantity_reserved")),
  ..row(tr("Rendelkezésre álló"), field(inventory, "quantity_available")),
  ..row(tr("Minimum készlet"), field(inventory, "minimum_stock")),
  ..row(tr("Maximum készlet"), field(inventory, "maximum_stock")),
  ..row(tr("Státusz"), field(inventory, "status")),
  ..row(tr("Pénznem"), field(inventory, "currency")),
  ..row(tr("Létrehozta"), field(inventory, "created_by")),
  ..row(tr("Létrehozva"), field(inventory, "created_at")),
  ..row(tr("Frissítve"), field(inventory, "updated_at")),
)

#pagebreak(weak: true)
