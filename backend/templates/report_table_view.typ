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

// A report table: payload `ReportTable` (common::report_table), the stock
// valuation report and the asset register.

#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#set page(paper: "a4", flipped: true, margin: (x: 1.5cm, y: 1.5cm), numbering: "1/1")
#set text(size: 8pt)

#text(size: 14pt, weight: "bold")[#doc.at("title", default: "")] \
#doc.at("subtitle", default: "")

#v(0.4cm)

#let header = doc.at("header", default: ())
#let rows = doc.at("rows", default: ())
#let numeric = doc.at("numeric_from", default: 1)

#table(
  columns: header.enumerate().map(((i, _)) => if i == 0 { 2.6fr } else { 1fr }),
  stroke: (x, y) => if y == 0 { (bottom: 0.6pt) } else { none },
  align: (x, y) => if x >= numeric { right } else { left },
  table.header(..header.map(h => text(weight: "bold")[#h])),
  ..rows.map(r => r.cells.map(c => if r.strong { text(weight: "bold")[#c] } else { c })).flatten(),
)

#for note in doc.at("notes", default: ()) [
  #note \
]
