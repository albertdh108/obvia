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

const NATIONAL_NUMBER_FORM =
    /^[0-9]{2}(0[0-9]|1[0-2]|2[0-9]|3[0-2]|4[0-9]|5[0-2])([0-2][0-9]|3[01])[0-9]{3}([0-8][0-9]|9[0-7])$/;

/**
 * Whether a typed Belgian national register (or BIS) number is valid: dots,
 * dashes, slashes and spaces allowed; check digits 97 - (first nine digits
 * mod 97), with a "2" in front for births from 2000. As on the server.
 */
export function nationalNumberValid(text: string): boolean {
    if (/[^0-9 .\-/]/.test(text)) return false;
    const digits = text.replace(/[^0-9]/g, "");
    if (!NATIONAL_NUMBER_FORM.test(digits)) return false;
    const base = Number(digits.slice(0, 9));
    const check = Number(digits.slice(9));
    return (
        97 - (base % 97) === check ||
        97 - ((2_000_000_000 + base) % 97) === check
    );
}

/** Translation keys of the field errors, as the server checks them. */
export type BeneficiaryErrorKeys = Partial<
    Record<
        | "first_name"
        | "last_name"
        | "national_number"
        | "birth_date"
        | "birth_place"
        | "profession",
        | "fiches_28150.error_national_number"
        | "fiches_28150.error_name_length"
        | "fiches_28150.error_birth_date"
        | "fiches_28150.error_birth_place_length"
        | "fiches_28150.error_profession_length"
    >
>;

/**
 * Checks the 281.50 part before anything is saved; null when it is fine
 * (or the flag is not set: nothing is kept then).
 */
export function checkBeneficiary(
    form: BeneficiaryForm,
    today: Date = new Date(),
): BeneficiaryErrorKeys | null {
    if (!form.is_beneficiary) return null;
    const errors: BeneficiaryErrorKeys = {};
    const tooLong = (text: string, max: number) =>
        [...text.trim()].length > max;
    if (
        form.national_number.trim() &&
        !nationalNumberValid(form.national_number)
    )
        errors.national_number = "fiches_28150.error_national_number";
    if (tooLong(form.first_name, 50))
        errors.first_name = "fiches_28150.error_name_length";
    if (tooLong(form.last_name, 50))
        errors.last_name = "fiches_28150.error_name_length";
    if (tooLong(form.birth_place, 255))
        errors.birth_place = "fiches_28150.error_birth_place_length";
    if (tooLong(form.profession, 100))
        errors.profession = "fiches_28150.error_profession_length";
    const birth = form.birth_date.trim();
    if (birth) {
        const date = new Date(`${birth}T00:00:00`);
        if (
            !/^\d{4}-\d{2}-\d{2}$/.test(birth) ||
            Number.isNaN(date.getTime()) ||
            date > today
        )
            errors.birth_date = "fiches_28150.error_birth_date";
    }
    return Object.keys(errors).length > 0 ? errors : null;
}
