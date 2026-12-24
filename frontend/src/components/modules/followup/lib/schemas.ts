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
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

const nullableString = z.string().nullish();

export const FOLLOWUP_STATUSES = [
    "action",
    "overdue",
    "none",
    "excluded",
] as const;
export type FollowupStatus = (typeof FOLLOWUP_STATUSES)[number];

export const customerFollowupSchema = z.looseObject({
    customer_id: z.string(),
    customer_name: z.string(),
    email: nullableString,
    language: z.string(),
    status: z.enum(FOLLOWUP_STATUSES),
    level: z.number(),
    level_name: nullableString,
    level_due: z.number().nullish(),
    level_due_name: nullableString,
    next_reminder: nullableString,
    overdue_count: z.number(),
    oldest_due_date: nullableString,
    total_overdue: z.string(),
    total_open: z.string(),
    credit: z.string(),
    excluded: z.boolean(),
    postponed_until: nullableString,
    note: z.string(),
});

export const chargesSchema = z.looseObject({
    interest_from: nullableString,
    days: z.number(),
    interest: z.string(),
    indemnity: z.string(),
    rates: z.array(z.string()),
    rate_missing_from: nullableString,
    waiting_until: nullableString,
    invoiced_until: nullableString,
    indemnity_invoiced: z.boolean(),
});

export const followupItemSchema = z.looseObject({
    target: z.string(),
    id: z.string(),
    number: z.string(),
    date: z.string(),
    due_date: z.string(),
    days_overdue: z.number(),
    amount: z.string(),
    open_amount: z.string(),
    reference: nullableString,
    blocked: z.boolean(),
    block_note: z.string(),
    level: z.number(),
    level_due: z.number().nullish(),
    repeat: z.boolean(),
    next_date: nullableString,
    charges: chargesSchema.nullish(),
});

const texts = z.record(z.string(), z.string());

export const levelSchema = z.looseObject({
    id: z.string(),
    sequence: z.number(),
    days: z.number(),
    send_email: z.boolean(),
    print_letter: z.boolean(),
    automatic: z.boolean(),
    add_interest: z.boolean(),
    names: texts,
    texts: texts,
});

export const historyEntrySchema = z.looseObject({
    at: z.string(),
    kind: z.string(),
    what: z.string(),
    level_sequence: z.number().nullish(),
    level_name: nullableString,
    by: nullableString,
    communication_id: nullableString,
    email_to: nullableString,
    total_open: nullableString,
    status: nullableString,
    detail: z.unknown(),
});

export const creditSchema = z.looseObject({
    kind: z.string(),
    number: z.string(),
    date: z.string(),
    amount: z.string(),
});

export const customerDetailSchema = customerFollowupSchema.extend({
    debtor: z.string(),
    items: z.array(followupItemSchema),
    credits: z.array(creditSchema),
    letter_level: z.number().nullish(),
    letter_with_charges: z.boolean(),
    levels: z.array(levelSchema),
    history: z.array(historyEntrySchema),
});

export const settingsSchema = z.looseObject({
    automatic: z.boolean(),
    tolerance: z.string(),
    consumer_damages_clause: z.boolean(),
    late_payment_rules: z.boolean(),
});

export const sentSchema = z.looseObject({
    communication_id: z.string(),
    advanced: z.boolean(),
});

export const isOverviewResponse = schemaGuard(
    successResponseSchema(z.array(customerFollowupSchema)),
);
export const isCountResponse = schemaGuard(successResponseSchema(z.number()));
export const isCustomerDetailResponse = schemaGuard(
    successResponseSchema(customerDetailSchema),
);
export const isLevelsResponse = schemaGuard(
    successResponseSchema(z.array(levelSchema)),
);
export const isSettingsResponse = schemaGuard(
    successResponseSchema(settingsSchema),
);
export const isSentResponse = schemaGuard(successResponseSchema(sentSchema));
export const isAnyResponse = schemaGuard(successResponseSchema(z.unknown()));

/** Field errors of the follow-up forms. */
export const fieldErrorsSchema = z.record(z.string(), z.string());
export const isFieldErrors = schemaGuard(fieldErrorsSchema);

export type CustomerFollowup = z.infer<typeof customerFollowupSchema>;
export type FollowupItem = z.infer<typeof followupItemSchema>;
export type Level = z.infer<typeof levelSchema>;
export type HistoryEntry = z.infer<typeof historyEntrySchema>;
export type CustomerDetail = z.infer<typeof customerDetailSchema>;
export type FollowupSettings = z.infer<typeof settingsSchema>;
export type Charges = z.infer<typeof chargesSchema>;
export type Credit = z.infer<typeof creditSchema>;
