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

import { Badge } from "@/components/ui/badge";
import { useTranslation } from "react-i18next";

interface TaxCategoryProps {
    taxCategory: string;
}

// Tax category codes that have a name in the language files.
const TAX_CATEGORIES = [
    "AK",
    "AAM",
    "TAM",
    "KBAET",
    "KBAUK",
    "EAM",
    "NAM",
    "ATK",
    "EUFAD37",
    "EUFADE",
    "EUE",
    "HO",
    "REFUNDABLE_VAT",
    "NONREFUNDABLE_VAT",
    // European categories (EN 16931), used outside Hungary
    "S",
    "Z",
    "E",
    "AE",
    "K",
    "G",
    "O",
] as const;

type TaxCategoryCode = (typeof TAX_CATEGORIES)[number];

function isTaxCategoryCode(value: string): value is TaxCategoryCode {
    return (TAX_CATEGORIES as readonly string[]).includes(value);
}

export default function TaxCategory({ taxCategory }: TaxCategoryProps) {
    const { t } = useTranslation();
    if (!isTaxCategoryCode(taxCategory)) {
        return (
            <Badge variant="destructive">{t("taxes.unknown_category")}</Badge>
        );
    }

    return (
        <Badge
            title={t(`taxes.categories.${taxCategory}`)}
            className="bg-blue-50 text-blue-700 dark:bg-blue-950 dark:text-blue-300"
        >
            {taxCategory}
        </Badge>
    );
}
