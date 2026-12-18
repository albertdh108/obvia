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

import { type ReactNode, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { ShieldAlert } from "lucide-react";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { useAuth } from "@/hooks/use_auth";
import {
    refreshAccess,
    useAccess,
} from "@/components/modules/access/lib/use_access";
import { useAppDispatch } from "@/store/hooks.ts";
import { twoFactorStatus } from "./lib/slice";
import { TwoFactorSetup } from "./TwoFactorSetup";

/**
 * The second factor before anything else (decision 17): a user whose role
 * requires it sees only its setup, or, when it is set up but this login
 * did not use it, the request to log in again with a code.
 */
export function TwoFactorGate({ children }: { children: ReactNode }) {
    const needed = useAccess().data?.two_factor?.needed ?? null;
    if (needed === "setup") return <TwoFactorRequired />;
    if (needed === "login") return <TwoFactorLoginAgain />;
    return children;
}

function TwoFactorRequired() {
    const { t } = useTranslation();
    const { logout } = useAuth();
    const dispatch = useAppDispatch();
    // The server reads the user's companies again: who is no
    // bedrijfsbeheerder any more is let through.
    useEffect(() => {
        dispatch(twoFactorStatus({ silent: true }))
            .unwrap()
            .then((result) => {
                if (result.kind === "success" && !result.data.data.required)
                    refreshAccess(true);
            })
            .catch(() => undefined);
    }, [dispatch]);
    return (
        <Card className="max-w-xl mx-auto" data-testid="two-factor-required">
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <ShieldAlert /> {t("two_factor.required_title")}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
                <p>{t("two_factor.required_text")}</p>
                <TwoFactorSetup
                    doneLabel={t("two_factor.done_login")}
                    onDone={logout}
                />
                <div className="text-right">
                    <Button variant="ghost" onClick={logout}>
                        {t("two_factor.logout")}
                    </Button>
                </div>
            </CardContent>
        </Card>
    );
}

function TwoFactorLoginAgain() {
    const { t } = useTranslation();
    const { logout } = useAuth();
    return (
        <Card className="max-w-xl mx-auto" data-testid="two-factor-login">
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <ShieldAlert /> {t("two_factor.login_title")}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
                <p>{t("two_factor.login_text")}</p>
                <Button onClick={logout}>{t("two_factor.login_again")}</Button>
            </CardContent>
        </Card>
    );
}
