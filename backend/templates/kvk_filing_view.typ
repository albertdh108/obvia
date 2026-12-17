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
// The balance sheet for the KvK filing of a micro or small Dutch company
// (BW Boek 2 art. 395a lid 4, or model C of the Besluit modellen
// jaarrekening), with last year's figures, to type into the KvK portal.
// The source of the layout is on the screen, not in this document.
#let labels = json(bytes(sys.inputs.at("labels", default: "{}")))
#let tr(text) = labels.at(text, default: text)
#let doc = json(bytes(sys.inputs.at("payload", default: "{}")))

#set page(paper: "a4", margin: (x: 1.8cm, y: 1.8cm), numbering: "1/1")
#set text(size: 9.5pt)

#text(size: 16pt, weight: "bold")[#doc.title] \
#text(size: 12pt)[#doc.company]
#if doc.provisional [ \ #text(fill: red, weight: "bold")[#tr("Ideiglenes")]]

#v(0.3cm)
#table(
  columns: (auto, 1fr),
  stroke: none,
  inset: 3pt,
  [#tr("KvK-szám")], [#doc.kvk_number],
  [#tr("Mérlegfordulónap")], [#doc.balance_date],
  [#tr("Méretkategória")], [#doc.class \ #text(size: 8pt)[#doc.reason]],
)
#text(size: 8pt)[#tr("Az eredmény felosztása nincs feldolgozva a mérlegben")]

#v(0.3cm)
#let has_previous = doc.previous_date != ""
#table(
  columns: if has_previous { (1fr, 8em, 8em) } else { (1fr, 8em) },
  stroke: (x, y) => if y == 0 { (bottom: 0.5pt) } else { none },
  inset: 4pt,
  align: (x, y) => if x == 0 { left } else { right },
  [], [*#doc.balance_date*], ..if has_previous { ([*#doc.previous_date*],) } else { () },
  ..doc.lines.map(l => {
    let name = if l.official == "" { l.label } else [#l.label \ #text(size: 7.5pt, style: "italic")[#l.official]]
    let name = pad(left: l.level * 1em, if l.heading or l.total { strong(name) } else { name })
    let cell(v) = if l.total { strong(v) } else { v }
    if has_previous { (name, cell(l.current), cell(l.previous)) } else { (name, cell(l.current)) }
  }).flatten(),
)

#if not doc.balanced [
  #text(fill: red, weight: "bold")[#tr("A mérleg nem egyezik, eltérés:") #doc.difference]
]

#if doc.small [
  #v(0.4cm)
  #text(size: 12pt, weight: "bold")[#tr("Kiegészítő melléklet")]

  #table(
    columns: (1fr, auto),
    stroke: none,
    inset: 3pt,
    [#tr("Átlagos létszám az üzleti évben")], [#doc.employees],
  )
  #tr("Értékelési elvek: töltse ki (ha adóügyi elveket alkalmaz, azt is említse)")
]
