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

import type { Beneficiary } from "./schemas";
import type { BeneficiaryInput } from "./service";

/** The 281.50 part of the contact form. */
export type BeneficiaryForm = Omit<BeneficiaryInput, "customer_id">;

export function emptyBeneficiary(): BeneficiaryForm {
    return {
        is_beneficiary: false,
        first_name: "",
        last_name: "",
        national_number: "",
        birth_date: "",
        birth_place: "",
        profession: "",
    };
}

export function beneficiaryFromApi(data: Beneficiary): BeneficiaryForm {
    return {
        is_beneficiary: data.is_beneficiary,
        first_name: data.first_name ?? "",
        last_name: data.last_name ?? "",
        national_number: data.national_number ?? "",
        birth_date: data.birth_date ?? "",
        birth_place: data.birth_place ?? "",
        profession: data.profession ?? "",
    };
}
