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

import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { useTranslation } from "react-i18next";

interface YesNoSelectProps {
    id: string;
    value: boolean;
    onChange: (value: boolean) => void;
    invalid?: boolean;
}

export function YesNoSelect({
    id,
    value,
    onChange,
    invalid,
}: YesNoSelectProps) {
    const { t } = useTranslation();
    return (
        <Select
            value={value ? "true" : "false"}
            onValueChange={(val) => onChange(val === "true")}
        >
            <SelectTrigger id={id} className="w-full" aria-invalid={invalid}>
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                <SelectItem value="true">{t("common.yes")}</SelectItem>
                <SelectItem value="false">{t("common.no")}</SelectItem>
            </SelectContent>
        </Select>
    );
}
