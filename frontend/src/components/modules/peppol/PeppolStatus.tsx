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

import { useTranslation } from "react-i18next";
import { Checkbox, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import { isPeppolStatus, type PeppolError } from "./lib/schemas";

/** Queued, sent, delivered or failed; nothing when not sent via Peppol. */
export function PeppolStatusBadge({
    status,
}: {
    status: string | null | undefined;
}) {
    const { t } = useTranslation();
    if (!isPeppolStatus(status)) return null;
    const variant =
        status === "failed"
            ? "destructive"
            : status === "delivered"
              ? "default"
              : "secondary";
    return (
        <Badge variant={variant} data-testid="peppol-status">
            {t(`peppol.status_${status}`)}
        </Badge>
    );
}

/** The problems reported for a document, with their rule when known. */
export function PeppolErrors({
    errors,
}: {
    errors: PeppolError[] | null | undefined;
}) {
    if (!errors || errors.length === 0) return null;
    return (
        <ul
            className="list-disc pl-5 text-sm text-destructive"
            data-testid="peppol-errors"
        >
            {errors.map((error, index) => (
                <li key={index}>
                    {error.message}
                    {error.rule ? (
                        <span className="ml-1 font-mono text-xs">
                            ({error.rule})
                        </span>
                    ) : null}
                </li>
            ))}
        </ul>
    );
}

/** "Peppol problem" filter of a list (label and checkbox, grid of 3). */
export function PeppolProblemFilter({
    checked,
    onChange,
}: {
    checked: boolean;
    onChange: (checked: boolean) => void;
}) {
    const { t } = useTranslation();
    return (
        <>
            <Label htmlFor="filter_peppol_problem">
                {t("peppol.problem_filter")}
            </Label>
            <div className="col-span-2">
                <Checkbox
                    id="filter_peppol_problem"
                    checked={checked}
                    onCheckedChange={(value) => onChange(value === true)}
                />
            </div>
        </>
    );
}

/** "via Peppol" on a purchase invoice that came in over the network. */
export function PeppolReceivedBadge({
    received,
}: {
    received: boolean | null | undefined;
}) {
    const { t } = useTranslation();
    if (!received) return null;
    return (
        <Badge variant="outline" data-testid="peppol-received">
            {t("peppol.received_badge")}
        </Badge>
    );
}
