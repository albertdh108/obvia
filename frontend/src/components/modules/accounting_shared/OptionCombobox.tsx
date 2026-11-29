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

import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
    Combobox,
    ComboboxContent,
    ComboboxEmpty,
    ComboboxInput,
    ComboboxItem,
    ComboboxList,
} from "@/components/ui/combobox";
import type { SelectOptionList } from "@/lib/interface";

interface OptionComboboxProps {
    id: string;
    options: SelectOptionList;
    value: string;
    onChange: (value: string) => void;
    placeholder?: string;
    invalid?: boolean;
    disabled?: boolean;
    "aria-label"?: string;
}

/** A searchable choice from a select list (value and title). */
export function OptionCombobox({
    id,
    options,
    value,
    onChange,
    placeholder,
    invalid,
    disabled,
    "aria-label": ariaLabel,
}: OptionComboboxProps) {
    const { t } = useTranslation();
    const titles = useMemo(
        () => new Map(options.map((option) => [option.value, option.title])),
        [options],
    );
    const values = useMemo(
        () => options.map((option) => option.value),
        [options],
    );
    const titleOf = useCallback(
        (code: string) => titles.get(code) ?? "",
        [titles],
    );

    return (
        <Combobox
            value={value === "" ? null : value}
            disabled={disabled}
            onValueChange={(val) =>
                onChange(typeof val === "string" ? val : "")
            }
            items={values}
            itemToStringLabel={titleOf}
        >
            <ComboboxInput
                id={id}
                placeholder={placeholder}
                aria-label={ariaLabel}
                aria-invalid={invalid}
            />
            <ComboboxContent>
                <ComboboxEmpty>{t("common.no_results")}</ComboboxEmpty>
                <ComboboxList>
                    {(code: string) => (
                        <ComboboxItem key={code} value={code}>
                            {titleOf(code)}
                        </ComboboxItem>
                    )}
                </ComboboxList>
            </ComboboxContent>
        </Combobox>
    );
}
