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

import type { ApprovalsTranslation } from "./hu";

/** French texts of approvals (see `./hu.ts`). */
export const approvalsFr: ApprovalsTranslation = {
    title: "Approbations",
    intro: "Demandes d'intégrations que la règle de l'entreprise fait approuver par une personne avant leur exécution. À l'approbation, la demande s'exécute avec les droits actuels de l'intégration, exactement telle qu'envoyée.",
    filter: {
        pending: "En attente",
        approved: "Approuvées",
        rejected: "Refusées",
        expired: "Expirées",
        all: "Toutes",
    },
    status: {
        pending: "En attente",
        executing: "En cours",
        executed: "Exécutée",
        failed: "Échouée",
        rejected: "Refusée",
        expired: "Expirée",
        cancelled: "Annulée",
        unknown: "Résultat inconnu",
    },
    reason: {
        policy: "Règle de l'entreprise",
        amount: "Au-dessus du montant",
        integration: "Toujours pour cette intégration",
    },
    requested_at: "Demandée",
    integration: "Intégration",
    operation: "Opération",
    what: "Contenu",
    expires_at: "Expire",
    empty: "Aucune demande.",
    open: "Ouvrir",
    back: "Retour à la liste",
    detail: "Demande d'approbation",
    reason_label: "Raison",
    channel: "Canal",
    channel_api: "API",
    channel_mcp: "MCP (assistant IA)",
    idempotency_key: "Clé d'idempotence",
    raw_body: "La demande exactement telle qu'envoyée",
    raw_hint:
        "C'est ce qui s'exécute à l'approbation ; elle ne peut pas être modifiée.",
    hash: "SHA-256",
    decided_by: "Décidée par",
    decided_at: "Décidée le",
    note: "Remarque",
    note_placeholder: "Facultative ; l'intégration la voit aussi",
    result: "Résultat",
    result_status: "Statut HTTP",
    approve: "Approuver et exécuter",
    reject: "Refuser",
    confirm_approve:
        "La demande s'exécute maintenant au nom de l'intégration. Continuer ?",
    approved: "Approuvée : {{status}}",
    rejected_done: "Vous avez refusé la demande.",
    runs_as:
        "À l'approbation, la demande s'exécute avec les droits actuels de l'intégration, pas les vôtres. Sans droit sur l'opération elle-même, vous ne pouvez pas l'approuver.",
    not_found: "La demande est introuvable.",
    summary: {
        document: "Document",
        number: "Numéro",
        year: "Année",
        contact: "Relation",
        name: "Nom",
        amount_net: "Montant HTVA",
        send_peppol: "Envoi via Peppol",
    },
    documents: {
        invoice: "Facture",
        quote: "Offre",
        sales_order: "Commande client",
        delivery_note: "Livraison",
        purchase_order: "Bon de commande",
        receipt: "Réception",
        contact: "Relation",
    },
    operations: {
        customers_create: "Créer une relation",
        customers_update: "Modifier une relation",
        quotes_create: "Créer une offre",
        quotes_issue: "Émettre une offre",
        sales_orders_create: "Créer une commande client",
        sales_orders_confirm: "Confirmer une commande client",
        delivery_notes_validate: "Valider une livraison",
        invoices_create: "Créer une facture",
        invoices_finalize: "Finaliser une facture",
        invoices_credit: "Établir une note de crédit",
        purchase_invoices_create: "Créer une facture d'achat",
        purchase_orders_create: "Créer un bon de commande",
        purchase_orders_confirm: "Confirmer un bon de commande",
        purchase_receipts_validate: "Valider une réception",
    },
    todo_pending: "Demandes en attente d'approbation : {{count}}",
    policy: {
        title: "Approbation",
        intro: "Quelles demandes une personne doit approuver avant qu'elles s'exécutent avec la clé API d'une intégration (API ou MCP). Approuve une personne qui a le droit aux approbations et à l'opération elle-même ; jamais l'intégration.",
        expiry_days: "Expiration (jours)",
        expiry_hint:
            "Une demande expire après ce nombre de jours sans décision (1-30).",
        required: "Approbation requise",
        min_amount: "Seulement au-dessus de (HTVA)",
        min_amount_hint:
            "Vide : toujours. Un document sans montant : toujours.",
        default_on: "par défaut : oui",
        integrations: "Par intégration",
        mode: "Mode",
        mode_company: "Règle de l'entreprise",
        mode_always: "Toute écriture avec approbation",
        save: "Enregistrer",
        saved: "La règle d'approbation est enregistrée.",
        inactive: "inactive",
    },
};
