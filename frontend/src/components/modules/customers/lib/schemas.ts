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

import { z } from "zod";
import {
    addressErrorsSchema,
    addressSchema,
} from "@/components/modules/address/lib/schemas";
import {
    paginatedSuccessResponseSchema,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullable();

export const customerUserInputSchema = z.looseObject({
    id: nullableString,
    name: z.string(),
    contact_name: z.string(),
    email: z.string(),
    phone_number: z.string(),
    vat_number: z.string().optional(),
    status: z.string().optional(),
    customer_type: z.string().optional(),
    language: z.string().nullish(),
    payment_days: z.number().nullish(),
    is_customer: z.boolean().optional(),
    is_supplier: z.boolean().optional(),
    iban: z.string().optional(),
    bic: z.string().optional(),
    registration_number: z.string().optional(),
    expense_account_id: z.string().nullish(),
    billing_address: addressSchema.nullish(),
    mailing_address: addressSchema.nullish(),
});

export const customerFormSchema = z.object(customerUserInputSchema.shape).omit({
    id: true,
});

export const customerSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    contact_name: nullableString,
    email: nullableString,
    phone_number: nullableString,
    vat_number: nullableString.optional(),
    status: z.string(),
    customer_type: z.string(),
    language: nullableString.optional(),
    payment_days: z.number().nullish(),
    is_customer: z.boolean().optional(),
    is_supplier: z.boolean().optional(),
    iban: nullableString.optional(),
    bic: nullableString.optional(),
    registration_number: nullableString.optional(),
    expense_account_id: nullableString.optional(),
    peppol_id: nullableString.optional(),
    on_peppol: z.boolean().nullish(),
    peppol_checked_at: nullableString.optional(),
    created_by_id: z.string(),
    created_at: z.string(),
    updated_at: z.string(),
    deleted_at: nullableString,
    billing_address: nullableString,
    mailing_address: nullableString,
});

export const customerFullSchema = customerSchema.extend({
    created_by: z.string(),
    billing_address: addressSchema.nullable(),
    mailing_address: addressSchema.nullable(),
});

export const customerErrorsSchema = z.looseObject({
    id: nullableString,
    name: nullableString,
    contact_name: nullableString,
    email: nullableString,
    phone_number: nullableString,
    vat_number: nullableString.optional(),
    status: nullableString,
    customer_type: nullableString,
    language: nullableString.optional(),
    payment_days: nullableString.optional(),
    is_customer: nullableString.optional(),
    is_supplier: nullableString.optional(),
    iban: nullableString.optional(),
    bic: nullableString.optional(),
    registration_number: nullableString.optional(),
    expense_account_id: nullableString.optional(),
    billing_address: addressErrorsSchema,
    mailing_address: addressErrorsSchema,
});

export const customerResolvedListSchema = z.array(customerFullSchema);
export const customerResponseSchema = successResponseSchema(customerSchema);
export const customerFullResponseSchema =
    successResponseSchema(customerFullSchema);
export const createCustomerResponseSchema = customerResponseSchema;
export const updateCustomerResponseSchema = customerResponseSchema;
export const deleteCustomerResponseSchema = successResponseSchema(
    z.looseObject({ message: z.string() }),
);
export const paginatedCustomerResolvedListResponseSchema =
    paginatedSuccessResponseSchema(customerResolvedListSchema);
