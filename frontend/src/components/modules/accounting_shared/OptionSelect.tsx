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
import type { SelectOptionList } from "@/lib/interface";

interface OptionSelectProps {
    id: string;
    options: SelectOptionList;
    value: string;
    onChange: (value: string) => void;
    placeholder?: string;
    "aria-label"?: string;
}

/** A plain select for short lists such as fiscal years. */
export function OptionSelect({
    id,
    options,
    value,
    onChange,
    placeholder,
    "aria-label": ariaLabel,
}: OptionSelectProps) {
    return (
        <Select value={value} onValueChange={onChange}>
            <SelectTrigger
                id={id}
                className="w-full"
                aria-label={ariaLabel}
            >
                <SelectValue placeholder={placeholder} />
            </SelectTrigger>
            <SelectContent>
                {options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                        {option.title}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
