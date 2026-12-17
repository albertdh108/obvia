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

import type { ApiResult } from "@/lib/api/types";
import { getErrorMessage } from "@/lib/api/messages";
import { toast } from "@/components/ui/toast-lib";
import i18n from "@/i18n";

// The same message within this window is shown once: a screen that makes
// several refused requests at once gets one toast, not one per request.
const REPEAT_WINDOW_MS = 3000;
const shown = new Map<string, number>();

/** Test only: forget the messages shown. */
export function resetShownErrors() {
    shown.clear();
}

/** Shows an error toast for any non-success result. Returns true if the result failed. */
export function notifyApiError(result: ApiResult<unknown, unknown>): boolean {
    if (result.kind === "success") return false;
    const message = getErrorMessage(result);
    if (message !== null) {
        // null = aborted, stay silent
        const now = Date.now();
        for (const [text, at] of shown) {
            if (now - at >= REPEAT_WINDOW_MS) shown.delete(text);
        }
        if (!shown.has(message)) {
            shown.set(message, now);
            toast.add({
                type: "error",
                title: i18n.t("common.error_title"),
                description: message,
            });
        }
    }
    return true;
}

/** Whether the server refused the request for a missing permission. */
export function isRefused(result: ApiResult<unknown, unknown>): boolean {
    return result.kind === "http_error" && result.status === 403;
}

/**
 * For an optional part of a screen: a refusal (403) stays silent, any other
 * error is shown. Call the thunk with `silent: true`.
 */
export function notifyUnlessRefused(
    result: ApiResult<unknown, unknown>,
): boolean {
    if (isRefused(result)) return true;
    return notifyApiError(result);
}
