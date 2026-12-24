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

import { currentLocale } from "@/i18n";
import type { ApiResult } from "@/lib/api/types";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { FileAnswer } from "@/lib/api/request";
import { openPopup, updateWindowWithPdfData } from "@/lib/utils";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";

/** A quantity or unit value for display, with `decimals` decimals. */
export function formatNumber(
    value: string | null | undefined,
    decimals = 2,
): string {
    const number = Number(value ?? "0");
    return new Intl.NumberFormat(currentLocale(), {
        minimumFractionDigits: decimals,
        maximumFractionDigits: decimals,
    }).format(Number.isFinite(number) ? number : 0);
}

/** Opens a PDF answer in a new window. */
export function openPdf(
    load: () => Promise<ApiResult<Uint8Array<ArrayBuffer>>>,
) {
    const handler = openPopup();
    if (!handler) return;
    load()
        .then((result) =>
            handleApiResult(result, {
                onSuccess: (data) => updateWindowWithPdfData(handler, data),
                onError: () => handler.close(),
            }),
        )
        .catch(() => handler.close());
}

/** Saves a CSV answer under `name`. */
export function downloadCsv(
    load: () => Promise<ApiResult<FileAnswer>>,
    name: string,
) {
    load()
        .then((result) => {
            if (result.kind === "success") saveBlob(result.data.blob, name);
        })
        .catch(() => undefined);
}

/** Options of a select from keys and their label. */
export function enumOptions<K extends string>(
    keys: readonly K[],
    label: (key: K) => string,
) {
    return keys.map((key) => ({ value: key, title: label(key) }));
}

/** The badge of a landed cost status. */
export function statusVariant(status: string) {
    if (status === "done") return "default" as const;
    if (status === "cancelled") return "outline" as const;
    return "secondary" as const;
}

/**
 * An amount for display with two decimals; unlike `formatAmount`, also
 * for amounts the server sends with more decimals (sums, "714.4200").
 */
export function formatMoney(value: string | null | undefined): string {
    return formatNumber(value, 2);
}
