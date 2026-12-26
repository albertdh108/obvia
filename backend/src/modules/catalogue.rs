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

//! The module catalogue with its names in the four languages (the texts
//! here are data, not keys of the i18n catalogue).

use super::{Manifest, Names};
use crate::access::Module;

/// Every module Obvia knows. A new module adds its line here, its crate
/// (or core feature) and, for existing companies, a migration row.
pub const CATALOGUE: &[Manifest] = &[
    Manifest {
        id: "partner_reports",
        name: Names {
            nl: "Ouderdomsbalansen en partnerkaart",
            en: "Aged balances and partner ledger",
            fr: "Balances âgées et grand livre des tiers",
            hu: "Korosítás és partnerkarton",
        },
        summary: Names {
            nl: "Openstaande vorderingen en schulden per ouderdom, en de kaart per klant of leverancier",
            en: "Open receivables and payables by age, and the ledger per customer or supplier",
            fr: "Créances et dettes ouvertes par ancienneté, et le compte par client ou fournisseur",
            hu: "Nyitott követelések és tartozások korosítva, és a partnerenkénti karton",
        },
        category: "accounting",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[],
    },
    Manifest {
        id: "followup",
        name: Names {
            nl: "Betalingsopvolging",
            en: "Payment follow-up",
            fr: "Suivi des paiements",
            hu: "Fizetési felszólítások",
        },
        summary: Names {
            nl: "Herinneringen en ingebrekestellingen voor vervallen klantfacturen",
            en: "Reminders and formal notices for overdue customer invoices",
            fr: "Rappels et mises en demeure pour les factures clients échues",
            hu: "Emlékeztetők és felszólítások a lejárt vevőszámlákra",
        },
        category: "accounting",
        depends: &["partner_reports"],
        country: None,
        default_active: true,
        owns: &[Module::Followup],
    },
    Manifest {
        id: "payments",
        name: Names {
            nl: "Betalingen aan leveranciers",
            en: "Supplier payments",
            fr: "Paiements fournisseurs",
            hu: "Szállítói kifizetések",
        },
        summary: Names {
            nl: "Betalingen en batchbetalingen met een SEPA-bestand",
            en: "Payments and batch payments with a SEPA file",
            fr: "Paiements et paiements groupés avec un fichier SEPA",
            hu: "Kifizetések és kötegelt kifizetések SEPA-fájllal",
        },
        category: "accounting",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::Payments],
    },
    Manifest {
        id: "stock_valuation",
        name: Names {
            nl: "Voorraadwaardering",
            en: "Stock valuation",
            fr: "Valorisation des stocks",
            hu: "Készletértékelés",
        },
        summary: Names {
            nl: "FIFO, gewogen gemiddelde of standaardprijs, met bijkomende aankoopkosten",
            en: "FIFO, average or standard cost, with landed costs",
            fr: "FIFO, coût moyen ou standard, avec frais d’approche",
            hu: "FIFO, átlagár vagy standard ár, beszerzési mellékköltségekkel",
        },
        category: "inventory",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::StockValuation],
    },
    Manifest {
        id: "assets",
        name: Names {
            nl: "Vaste activa",
            en: "Fixed assets",
            fr: "Immobilisations",
            hu: "Tárgyi eszközök",
        },
        summary: Names {
            nl: "Activa, afschrijvingstabellen en de geboekte afschrijvingen",
            en: "Assets, depreciation boards and the posted depreciation",
            fr: "Immobilisations, tableaux d’amortissement et amortissements comptabilisés",
            hu: "Eszközök, értékcsökkenési tervek és a könyvelt értékcsökkenés",
        },
        category: "accounting",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::Assets],
    },
    Manifest {
        id: "sales_orders",
        name: Names {
            nl: "Verkooporders en leveringen",
            en: "Sales orders and deliveries",
            fr: "Commandes clients et livraisons",
            hu: "Vevői rendelések és szállítólevelek",
        },
        summary: Names {
            nl: "Een offerte wordt een order, een order wordt geleverd en gefactureerd",
            en: "A quote becomes an order, an order is delivered and invoiced",
            fr: "Un devis devient une commande, livrée puis facturée",
            hu: "Az árajánlatból rendelés lesz, a rendelést szállítják és számlázzák",
        },
        category: "sales",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::SalesOrders, Module::Deliveries],
    },
    Manifest {
        id: "purchase_orders",
        name: Names {
            nl: "Inkooporders en ontvangsten",
            en: "Purchase orders and receipts",
            fr: "Commandes fournisseurs et réceptions",
            hu: "Beszerzési rendelések és bevételezések",
        },
        summary: Names {
            nl: "Offerteaanvragen, inkooporders, ontvangsten en de controle van leveranciersfacturen",
            en: "Requests for quotation, purchase orders, receipts and the matching of vendor bills",
            fr: "Demandes de prix, commandes fournisseurs, réceptions et contrôle des factures",
            hu: "Ajánlatkérések, beszerzési rendelések, bevételezések és a szállítói számlák egyeztetése",
        },
        category: "purchases",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::PurchaseOrders, Module::Receipts],
    },
    Manifest {
        id: "vat_regimes",
        name: Names {
            nl: "Invoeraangiften",
            en: "Import declarations",
            fr: "Déclarations d’importation",
            hu: "Vámáru-nyilatkozatok",
        },
        summary: Names {
            nl: "De btw bij invoer van buiten de EU, uit de douaneaangifte",
            en: "The import VAT of goods from outside the EU, from the customs declaration",
            fr: "La TVA à l’importation hors UE, depuis la déclaration en douane",
            hu: "Az EU-n kívülről behozott áru import áfája a vámáru-nyilatkozatból",
        },
        category: "accounting",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[],
    },
    Manifest {
        id: "peppol",
        name: Names {
            nl: "Peppol",
            en: "Peppol",
            fr: "Peppol",
            hu: "Peppol",
        },
        summary: Names {
            nl: "Elektronische facturen versturen en ontvangen via Peppol",
            en: "Send and receive electronic invoices over Peppol",
            fr: "Envoyer et recevoir des factures électroniques via Peppol",
            hu: "Elektronikus számlák küldése és fogadása Peppolon",
        },
        category: "sales",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::Peppol],
    },
    Manifest {
        id: "integrations",
        name: Names {
            nl: "Integraties",
            en: "Integrations",
            fr: "Intégrations",
            hu: "Integrációk",
        },
        summary: Names {
            nl: "API-sleutels, webhooks en de koppeling met andere programma's",
            en: "API keys, webhooks and the link with other programs",
            fr: "Clés API, webhooks et la liaison avec d’autres programmes",
            hu: "API-kulcsok, webhookok és a kapcsolat más programokkal",
        },
        category: "technical",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::Integrations],
    },
    Manifest {
        id: "mcp",
        name: Names {
            nl: "MCP-server",
            en: "MCP server",
            fr: "Serveur MCP",
            hu: "MCP-szerver",
        },
        summary: Names {
            nl: "AI-assistenten werken met een API-sleutel, met dezelfde rechten als de API",
            en: "AI assistants work with an API key, with the same rights as the API",
            fr: "Les assistants IA travaillent avec une clé API, avec les mêmes droits que l’API",
            hu: "MI-asszisztensek API-kulccsal dolgoznak, az API-val azonos jogokkal",
        },
        category: "technical",
        depends: &["integrations"],
        country: None,
        default_active: true,
        owns: &[],
    },
    Manifest {
        id: "data_import",
        name: Names {
            nl: "Gegevens importeren",
            en: "Data import",
            fr: "Importation de données",
            hu: "Adatimport",
        },
        summary: Names {
            nl: "Overstappen naar Obvia: rekenbladen, e-facturen en Odoo",
            en: "Move into Obvia: spreadsheets, e-invoices and Odoo",
            fr: "Passer à Obvia : tableurs, factures électroniques et Odoo",
            hu: "Átállás az Obviára: táblázatok, e-számlák és Odoo",
        },
        category: "technical",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::DataImport],
    },
    Manifest {
        id: "currency",
        name: Names {
            nl: "Vreemde munten",
            en: "Foreign currencies",
            fr: "Devises étrangères",
            hu: "Devizák",
        },
        summary: Names {
            nl: "Offertes, facturen, aankopen en bank in andere munten, koersen van de ECB en wisselverschillen",
            en: "Quotes, invoices, purchases and bank in other currencies, ECB rates and exchange differences",
            fr: "Devis, factures, achats et banque en devises, cours de la BCE et différences de change",
            hu: "Árajánlatok, számlák, beszerzések és bank devizában, EKB-árfolyamok és árfolyam-különbözetek",
        },
        category: "accounting",
        depends: &[],
        country: None,
        default_active: true,
        owns: &[Module::Currencies],
    },
    Manifest {
        id: "be_intervat",
        name: Names {
            nl: "Intervat-XML",
            en: "Intervat XML",
            fr: "XML Intervat",
            hu: "Intervat XML",
        },
        summary: Names {
            nl: "De btw-aangifte en de listings als XML voor Intervat (België)",
            en: "The VAT return and listings as XML for Intervat (Belgium)",
            fr: "La déclaration TVA et les listings en XML pour Intervat (Belgique)",
            hu: "Az áfabevallás és a listák XML-ben az Intervat számára (Belgium)",
        },
        category: "localization",
        depends: &[],
        country: Some("BE"),
        default_active: true,
        owns: &[],
    },
];
