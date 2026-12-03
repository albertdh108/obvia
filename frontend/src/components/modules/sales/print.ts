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

import { handleApiResult } from "@/lib/api/handleApiResult";
import { openPopup, updateWindowWithPdfData } from "@/lib/utils.ts";
import type { AppDispatch } from "@/store";
import { printDocument } from "./lib/slice";
import type { DocumentKind } from "./lib/service";

/** Opens the PDF of a quote or invoice in a new window. */
export function openDocumentPdf(
    dispatch: AppDispatch,
    kind: DocumentKind,
    uuid: string,
) {
    const handler = openPopup();
    if (!handler) return;
    dispatch(printDocument({ kind, uuid }))
        .unwrap()
        .then((result) =>
            handleApiResult(result, {
                onSuccess: (data) => updateWindowWithPdfData(handler, data),
                onError: () => handler.close(),
            }),
        )
        .catch(() => handler.close());
}
