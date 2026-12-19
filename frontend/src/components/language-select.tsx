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

import { Languages } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select";
import { LANGUAGES, isLanguageCode, setLanguage } from "@/i18n";
import { cn } from "@/lib/utils";

export function LanguageSelect({ className }: { className?: string }) {
    const { t, i18n } = useTranslation();
    const current = i18n.resolvedLanguage ?? i18n.language;

    return (
        <Select
            value={current}
            onValueChange={(value) => {
                if (isLanguageCode(value)) {
                    void setLanguage(value);
                }
            }}
        >
            <SelectTrigger
                className={cn("w-full", className)}
                aria-label={t("common.language")}
            >
                <Languages />
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                {LANGUAGES.map((language) => (
                    <SelectItem
                        key={language.code}
                        value={language.code}
                        lang={language.code}
                    >
                        {language.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
