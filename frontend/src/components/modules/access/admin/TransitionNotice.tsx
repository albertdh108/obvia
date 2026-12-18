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

import { useEffect, useState } from "react";
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Info } from "lucide-react";
import { Button } from "@/components/ui";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert.tsx";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "../lib/use_access";
import type { Member } from "../lib/admin_service";
import { transitionalMembers } from "../lib/admin";
import { listMembers } from "../lib/admin_slice";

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

/** The notice on the dashboard: read only for who administers users. */
export function DashboardTransitionNotice() {
    const dispatch = useAppDispatch();
    const { hasActiveDatabase } = useAuth();
    const administers = useCan("users", "administer");
    const [members, setMembers] = useState<Member[]>([]);
    const asks = administers && hasActiveDatabase;

    useEffect(() => {
        if (!asks) return;
        const request = dispatch(listMembers({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setMembers(result.data.data);
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [asks, dispatch]);

    if (!asks) return null;
    return <TransitionNotice members={members} link />;
}
