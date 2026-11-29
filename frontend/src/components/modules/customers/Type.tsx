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

interface TypeProps {
    type: string;
}

export default function Type({ type }: TypeProps) {
    const { t } = useTranslation();
    switch (type) {
        case "natural":
            return (
                <Badge className="bg-purple-50 text-purple-700 dark:bg-purple-950 dark:text-purple-300">
                    {t("customers.natural_person")}
                </Badge>
            );
        case "legal":
            return (
                <Badge className="bg-sky-50 text-sky-700 dark:bg-sky-950 dark:text-sky-300">
                    {t("customers.legal_person")}
                </Badge>
            );
        default:
            return (
                <Badge variant="destructive">
                    {t("customers.unknown_type")}
                </Badge>
            );
    }
}
