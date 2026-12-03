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

/** A native select that stands in for the option lists in tests. */
export function NativeSelect({
    id,
    options,
    value,
    onChange,
}: {
    id: string;
    options: { value: string; title: string }[];
    value: string;
    onChange: (value: string) => void;
}) {
    return (
        <select
            data-testid={id}
            value={value}
            onChange={(e) => onChange(e.target.value)}
        >
            <option value="" />
            {options.map((option) => (
                <option key={option.value} value={option.value}>
                    {option.title}
                </option>
            ))}
        </select>
    );
}
