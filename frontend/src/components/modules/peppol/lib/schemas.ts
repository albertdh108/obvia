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

import { z } from "zod";
import {
    anySuccessResponseSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();

/** Status of a sent document at the access point. */
export const PEPPOL_STATUSES = [
    "queued",
    "sending",
    "sent",
    "delivered",
    "failed",
] as const;
export type PeppolStatus = (typeof PEPPOL_STATUSES)[number];
export function isPeppolStatus(value: unknown): value is PeppolStatus {
    return (
        typeof value === "string" &&
        (PEPPOL_STATUSES as readonly string[]).includes(value)
    );
}

/** One problem the access point or our own checks reported. */
export const peppolErrorSchema = z.looseObject({
    message: z.string(),
    rule: nullableString,
});

export const peppolSetupSchema = z.looseObject({
    enabled: z.boolean().nullish(),
    provider: nullableString,
    playground: z.boolean().nullish(),
    company_registered: z.boolean().nullish(),
    own_peppol_id: nullableString,
    verification_url: nullableString,
});

export const registerCompanySchema = z.looseObject({
    verification_url: nullableString,
});

export const customerPeppolSchema = z.looseObject({
    on_peppol: z.boolean().nullish(),
    peppol_id: nullableString,
    peppol_checked_at: nullableString,
});

/** A received document that could not become a draft purchase invoice. */
export const inboxItemSchema = z.looseObject({
    id: z.string(),
    received_at: nullableString,
    counterparty_id: nullableString,
    supplier_name: nullableString,
    document_number: nullableString,
    reason: nullableString,
});

export const isPeppolSetupResponse = schemaGuard(
    successResponseSchema(peppolSetupSchema),
);
export const isRegisterCompanyResponse = schemaGuard(
    successResponseSchema(registerCompanySchema),
);
export const isCustomerPeppolResponse = schemaGuard(
    successResponseSchema(customerPeppolSchema),
);
export const isInboxResponse = schemaGuard(
    successResponseSchema(z.array(inboxItemSchema)),
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type PeppolError = z.infer<typeof peppolErrorSchema>;
export type PeppolSetup = z.infer<typeof peppolSetupSchema>;
export type CustomerPeppol = z.infer<typeof customerPeppolSchema>;
export type InboxItem = z.infer<typeof inboxItemSchema>;
