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

// Extract data from JSON
#let handover = json(bytes(sys.inputs.at("payload", default: "{}")))
#let customer = handover.customer
#let owner_profile = handover.owner_profile

#let display-value(value, fallback: "-") = {
  if value == none or value == "" {
    fallback
  } else {
    value
  }
}

#set page(
  margin: (top: 2cm, bottom: 2cm, left: 2cm, right: 2cm),
  numbering: "1 / 1",
  header: [
    #grid(
      columns: (1fr, auto),
      align(left)[#text(10pt)[
        #display-value(
          if owner_profile.name == "" {
            owner_profile.email
          } else if owner_profile.email == "" {
            owner_profile.name
          } else {
            owner_profile.name + " <" + owner_profile.email + ">"
          },
          fallback: tr("Beállítások / Saját adatok / Név"),
        )
      ]],
      align(right)[#text(10pt)[#tr("Átadás-átvételi adatlap")]],
    )
    #line(length: 100%)
  ],
  footer: [
    #line(length: 100%)
    #grid(
      columns: (1fr, auto),
      align(left)[#text(9pt, fill: rgb("000000"))[
        #display-value(
          owner_profile.website,
          fallback: tr("Beállítások / Saját adatok / Weboldal"),
        )
      ]],
      align(right)[#text(9pt, fill: rgb("000000"))[
        #display-value(
          owner_profile.billing_address,
          fallback: tr("Beállítások / Saját adatok / Számlázási cím"),
        )
      ]],
    )
  ],
)

#let row(label, value) = [
  #grid(
    columns: (4.6cm, 1fr),
    gutter: 0.35cm,
    [#text(weight: "bold")[#label:]],
    [#display-value(value)],
  )
]

#let section(title) = [
  #v(0.35cm)
  #block(
    fill: rgb("EAEAEA"),
    inset: (x: 10pt, y: 6pt),
    radius: 4pt,
    width: 100%,
  )[
    #text(size: 11pt, weight: "bold")[#title]
  ]
  #v(0.2cm)
]

#align(center)[
  #text(size: 18pt, weight: "bold")[#tr("Átadás-átvételi adatlap")]
]

#v(0.2cm)

#align(center)[
  #text(10pt)[#tr("Átvételi és ügyfélkapcsolati adatok")]
]

#v(0.6cm)

#section(tr("Átvétel adatai"))

#row(tr("Azonosító"), handover.display_id)
#row(tr("Átvétel időpontja"), handover.received_at)
#row(tr("Átvevő"), handover.accepted_by)

#section(tr("Ügyfél adatai"))

#row(tr("Ügyfél azonosító"), customer.id)
#row(tr("Ügyfél neve"), customer.name)
#row(tr("Kapcsolattartó neve"), customer.contact_name)
#row(tr("E-mail cím"), customer.email)
#row(tr("Telefonszám"), customer.phone_number)
#row(tr("Ügyféltípus"), customer.customer_type)
#row(tr("Számlázási cím"), customer.billing_address)
#row(tr("Levelezési cím"), customer.mailing_address)

#section(tr("Átvett eszköz adatai"))

#row(tr("Gyártó"), handover.item_make)
#row(tr("Modell"), handover.item_model)
#row(tr("Azonosító típusa"), handover.item_identifier_type)
#row(tr("Azonosító"), handover.item_identifier_value)
#row(tr("Bejelentett hiba"), handover.reported_issue)
#row(tr("Állapot átvételkor"), handover.condition_at_receipt)
#row(
  tr("Átadott tartozékok"),
  if handover.included_accessories == none or handover.included_accessories.len() == 0 {
    none
  } else {
    handover.included_accessories.join(", ")
  },
)

#section(tr("Engedélyezett munkák"))

#row(tr("Engedélyezett munka"), handover.authorized_work)
#row(tr("Javítási értékhatár"), handover.repair_limit)
#row(tr("Feltételek verziója"), handover.terms_version)

#section(tr("Nyilvántartási adatok"))

#row(tr("Létrehozva"), handover.created_at)

#v(0.8cm)

#grid(
  columns: (1fr, 1fr),
  gutter: 1.5cm,
  [
    #v(1.2cm)
    #line(length: 100%)
    #align(center)[#text(9pt)[#tr("Ügyfél aláírása")]]
  ],
  [
    #v(1.2cm)
    #line(length: 100%)
    #align(center)[#text(9pt)[#tr("Átvevő aláírása")]]
  ],
)
