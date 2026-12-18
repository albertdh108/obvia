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

import { useCallback, useRef, useState } from "react";
import { currentLocale } from "@/i18n";
import { getErrorMessage } from "@/lib/api/messages";
import type { ApiResult } from "@/lib/api/types";

export function formatDate(value: string): string {
    const date = new Date(value);
    return isNaN(date.getTime())
        ? ""
        : date.toLocaleDateString(currentLocale());
}

export function formatDateTime(value: string): string {
    const date = new Date(value);
    return isNaN(date.getTime()) ? "" : date.toLocaleString(currentLocale());
}

/**
 * Runs one request at a time; a failure becomes the problem shown on the
 * screen (the server's message, in the user's language), a success clears
 * it. Field errors go to `onFields` when given.
 */
export function useRunner() {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const running = useRef(false);
    const run = useCallback(
        async <T, E>(
            call: () => Promise<ApiResult<T, E>>,
            onSuccess: (data: T) => void,
            onFields?: (fields: E) => void,
        ): Promise<boolean> => {
            if (running.current) return false;
            running.current = true;
            setBusy(true);
            try {
                const result = await call();
                if (result.kind === "success") {
                    setProblem(null);
                    onSuccess(result.data);
                    return true;
                }
                const fields =
                    result.kind === "http_error"
                        ? result.body?.error.fields
                        : undefined;
                if (fields !== undefined && onFields) onFields(fields);
                setProblem(getErrorMessage(result));
                return false;
            } catch {
                return false;
            } finally {
                running.current = false;
                setBusy(false);
            }
        },
        [],
    );
    return { busy, problem, setProblem, run };
}
