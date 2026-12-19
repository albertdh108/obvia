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

import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Info } from "lucide-react";
import { Button } from "@/components/ui";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert.tsx";
import type { Member } from "../lib/admin_service";
import { transitionalMembers } from "../lib/admin";

export const MEMBERS_PATH = "/tagok";

/**
 * The reminder for whoever administers users while members still hold the
 * transitional role lid (overgang) (decision 1): give them real roles.
 */
export function TransitionNotice({
    members,
    link,
}: {
    members: Member[];
    link: boolean;
}) {
    const { t } = useTranslation();
    const count = transitionalMembers(members).length;
    if (count === 0) return null;
    return (
        <Alert className="mb-4 text-left" data-testid="transition-notice">
            <Info />
            <AlertTitle>{t("access.transition.title")}</AlertTitle>
            <AlertDescription>
                <p>{t("access.transition.text", { count })}</p>
                {link && (
                    <Button variant="outline" size="sm" asChild>
                        <Link to={MEMBERS_PATH}>
                            {t("access.transition.action")}
                        </Link>
                    </Button>
                )}
            </AlertDescription>
        </Alert>
    );
}
