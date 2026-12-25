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

import type { PurchaseOrdersTranslation } from "./hu";

/** French texts of purchase orders (see `./hu.ts`). */
export const purchaseOrdersFr: PurchaseOrdersTranslation = {
    add_line: "Ajouter une ligne",
    approval_amount: "Approuver au-delà de (HTVA)",
    approval_enabled: "Approbation des bons de commande",
    approval_hint:
        "Ce montant dépasse la limite d'approbation : après confirmation, la commande attend l'approbation.",
    approve: "Approuver",
    backorder: "Créer un reliquat pour ce qui n'est pas reçu maintenant",
    bill_control: "Contrôle des factures",
    bill_control_hint:
        "Commandé : le fournisseur facture la quantité commandée. Reçu : seulement ce qui est reçu (services toujours comme commandé).",
    billed: "Facturé",
    cancel: "Annuler",
    choose_order: "Choisir un bon de commande",
    confirm: "Confirmer la commande",
    create_bill: "Créer la facture",
    currency: "Devise",
    date_end: "Valable jusqu'au",
    date_start: "Valable à partir du",
    delay_days: "Délai de livraison (jours)",
    description: "Description",
    discount: "Remise %",
    done_date: "Reçu le",
    draft_number: "Brouillon",
    edit: "Modifier la demande de prix",
    email: "Adresse e-mail",
    expense_account: "Compte de charges des factures issues des commandes",
    link_bill: "Lier à la commande",
    lock: "Verrouiller",
    lock_confirmed: "Verrouiller les commandes confirmées",
    match_title: "Rapprochement à trois voies",
    min_qty: "Quantité minimale",
    net: "Net",
    new: "Nouvelle demande de prix",
    no_receipts: "Aucune réception.",
    notes: "Remarques",
    nothing: "Aucune commande.",
    not_linked: "Non lié",
    number: "Numéro",
    open: "ouvert : {{value}}",
    order: "Bon de commande",
    order_date: "Date de commande",
    ordered: "Commandé",
    order_line: "Ligne de commande",
    order_price: "Prix commandé",
    origin: "Réception de",
    over_received: "Plus facturé que reçu",
    pdf: "PDF",
    planned_date: "Arrivée prévue",
    price_off: "Prix hors tolérance",
    difference_failed: "Écart de prix non comptabilisé",
    unlink_bill: "Délier de la commande",
    approval_only_approvers:
        "Seul qui peut approuver les commandes peut modifier l'approbation.",
    price_tolerance: "Tolérance de prix (%)",
    price_tolerance_block:
        "Refuser une facture dont le prix est hors tolérance",
    print: "Imprimer",
    product: "Produit",
    quantity: "Quantité",
    receive: "Recevoir les produits",
    received: "Reçu",
    remove_line: "Supprimer la ligne",
    return: "Retour",
    send: "Envoyer",
    send_title: "Envoyer par e-mail",
    sent: "Envoyé.",
    set_draft: "Remettre en demande de prix",
    supplier: "Fournisseur",
    supplier_required: "Choisissez un fournisseur",
    to_receive: "À recevoir",
    to_return: "À retourner",
    total: "Total",
    total_net: "Total (HTVA)",
    unit_price: "Prix unitaire",
    unlock: "Déverrouiller",
    validate: "Valider",
    validated: "Validé ; le stock est mis à jour.",
    validity: "Validité",
    vat_rate: "Taux de TVA",
    vendor_code: "Code fournisseur",
    vendor_reference: "Référence fournisseur",
    warehouse: "Entrepôt",
    view: "Bon de commande",
    receipt_view: "Réception",
    status: {
        draft: "Demande de prix",
        sent: "Demande de prix envoyée",
        to_approve: "À approuver",
        purchase: "Bon de commande",
        done: "Verrouillé",
        cancel: "Annulé",
    },
    billing: {
        no: "Rien à facturer",
        to_bill: "En attente de facture",
        billed: "Entièrement facturé",
    },
    receipt: {
        pending: "Non reçu",
        partial: "Partiellement reçu",
        full: "Entièrement reçu",
    },
    receipt_state: {
        ready: "Prêt",
        done: "Fait",
    },
    policy: {
        received: "Sur les quantités reçues",
        ordered: "Sur les quantités commandées",
    },
    document: {
        receipt: "Réception",
        return: "Retour",
        invoice: "Facture",
        credit_note: "Note de crédit",
    },
};
