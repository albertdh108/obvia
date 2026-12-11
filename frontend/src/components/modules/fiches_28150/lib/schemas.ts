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
/** Amounts as text. */
const amount = z.union([z.string(), z.number()]).nullish();
const messages = z.array(z.string()).nullish();

/** The 281.50 data of a supplier. */
export const beneficiarySchema = z.looseObject({
    customer_id: z.string(),
    is_supplier: z.boolean().nullish(),
    is_beneficiary: z.boolean(),
    customer_type: nullableString,
    first_name: nullableString,
    last_name: nullableString,
    national_number: nullableString,
    national_number_masked: nullableString,
    birth_date: nullableString,
    birth_place: nullableString,
    profession: nullableString,
    updated_at: nullableString,
});

/** Field errors of the 281.50 data. */
export const beneficiaryErrorSchema = z.looseObject({
    customer_id: nullableString,
    first_name: nullableString,
    last_name: nullableString,
    national_number: nullableString,
    birth_date: nullableString,
    birth_place: nullableString,
    profession: nullableString,
});

export const reportRowSchema = z.looseObject({
    customer_id: z.string(),
    name: nullableString,
    kind: nullableString,
    identification: nullableString,
    box_2060: amount,
    box_2061: amount,
    box_2062: amount,
    box_2063: amount,
    total: amount,
    excluded: amount,
    status: nullableString,
    sequence: z.number().nullish(),
    problems: messages,
    warnings: messages,
});

export const reportSchema = z.looseObject({
    year: z.number(),
    debtor: z.looseObject({
        name: nullableString,
        enterprise_number: nullableString,
        address: nullableString,
        problems: messages,
    }),
    contact: z.looseObject({
        first_name: nullableString,
        last_name: nullableString,
        email: nullableString,
        phone: nullableString,
    }),
    rows: z.array(reportRowSchema),
    problems: messages,
    fiche_count: z.number().nullish(),
    can_download: z.boolean(),
});

/** Field errors of the file (contact e-mail and phone). */
export const jsonlErrorSchema = z.looseObject({
    year: nullableString,
    email: nullableString,
    phone: nullableString,
});

export const isBeneficiaryResponse = schemaGuard(
    successResponseSchema(beneficiarySchema),
);
export const isBeneficiaryError = schemaGuard(beneficiaryErrorSchema);
export const isReportResponse = schemaGuard(
    successResponseSchema(reportSchema),
);
export const isJsonlError = schemaGuard(jsonlErrorSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type Beneficiary = z.infer<typeof beneficiarySchema>;
export type BeneficiaryErrors = z.infer<typeof beneficiaryErrorSchema>;
export type ReportRow = z.infer<typeof reportRowSchema>;
export type Report = z.infer<typeof reportSchema>;
export type JsonlErrors = z.infer<typeof jsonlErrorSchema>;
