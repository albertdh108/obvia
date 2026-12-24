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

import type { TFunction } from "i18next";
import { openPopup } from "@/lib/utils.ts";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import type { AppDispatch } from "@/store";
import {
    reportFile,
    type AgedItem,
    type AgedQuery,
    type LedgerQuery,
} from "./partner";

/** The headers of the buckets: not due, 1-30, ..., older. */
export function bucketLabels(t: TFunction): string[] {
    return [
        t("reports.not_due"),
        "1-30",
        "31-60",
        "61-90",
        "91-120",
        t("reports.older"),
    ];
}

/** What an item shows as its number. */
export function itemLabel(item: AgedItem, t: TFunction): string {
    if (item.kind === "payment") return t("reports.kind_payment");
    if (item.kind === "other" && item.unexplained) {
        return t("reports.kind_unexplained");
    }
    if (item.kind === "other") return t("reports.kind_other");
    if (item.kind === "opening_item" && item.number === "") {
        return t("reports.kind_opening_item");
    }
    return item.number;
}

/** Downloads the CSV, or opens the PDF in a new window. */
export function exportReport(
    dispatch: AppDispatch,
    report: "aged" | "partner_ledger",
    format: "csv" | "pdf",
    query: AgedQuery | LedgerQuery,
) {
    const handler = format === "pdf" ? openPopup() : undefined;
    if (format === "pdf" && !handler) return;
    dispatch(reportFile({ report, format, query }))
        .unwrap()
        .then((result) => {
            if (result.kind !== "success") {
                handler?.close();
                return;
            }
            const { blob } = result.data;
            if (handler) {
                const url = URL.createObjectURL(
                    new Blob([blob], { type: "application/pdf" }),
                );
                handler.location.href = url;
                setTimeout(() => URL.revokeObjectURL(url), 60_000);
            } else {
                saveBlob(blob, `${report}_${query.side}.csv`);
            }
        })
        .catch(() => handler?.close());
}
