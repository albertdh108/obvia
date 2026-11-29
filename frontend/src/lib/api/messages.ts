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
import i18n from "@/i18n";

// HTTP statuses that have their own message in the language files.
const STATUS_MESSAGES = [
    400, 401, 403, 404, 408, 409, 413, 415, 422, 500, 502, 503, 504,
] as const;

type StatusWithMessage = (typeof STATUS_MESSAGES)[number];

function hasStatusMessage(status: number): status is StatusWithMessage {
    return (STATUS_MESSAGES as readonly number[]).includes(status);
}

export function getErrorMessage(
    result: Exclude<ApiResult<unknown, unknown>, { kind: "success" }>,
): string | null {
    switch (result.kind) {
        case "aborted":
            return null;
        case "timeout":
            return i18n.t("errors.timeout");
        case "network_error":
            return result.offline
                ? i18n.t("errors.offline")
                : i18n.t("errors.network");
        case "rate_limited":
            return result.retryAfterSeconds !== undefined
                ? i18n.t("errors.rate_limited_seconds", {
                      seconds: result.retryAfterSeconds,
                  })
                : i18n.t("errors.rate_limited");
        case "invalid_response":
            return i18n.t("errors.invalid_response");
        case "http_error":
            return (
                result.body?.error.message ??
                (hasStatusMessage(result.status)
                    ? i18n.t(`errors.status.${result.status}`)
                    : result.status >= 500
                      ? i18n.t("errors.server_error", { status: result.status })
                      : i18n.t("errors.request_failed", {
                            status: result.status,
                        }))
            );
    }
}
