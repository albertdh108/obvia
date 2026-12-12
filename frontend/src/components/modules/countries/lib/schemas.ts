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

/** The reports a country pack can have (`GET /api/countries/company`). */
export const PACK_REPORTS = [
    "vat_returns",
    "vat_listings",
    "fiches_28150",
    "annual_accounts",
] as const;
export type PackReport = (typeof PACK_REPORTS)[number];

/** What the pack of the active company offers. */
export const companyPackSchema = z.looseObject({
    country: z.string().nullish(),
    pack: z.string(),
    reports: z.array(z.string()),
    bank_formats: z.array(z.string()),
    chart_templates: z.array(z.string()),
});
export type CompanyPack = z.infer<typeof companyPackSchema>;

export const isCompanyPackResponse = schemaGuard(
    successResponseSchema(companyPackSchema),
);
