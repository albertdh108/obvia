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

import React, { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import type { PeppolSetup } from "./lib/schemas";
import { peppolStatus, registerCompany } from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

/**
 * What the installation knows of Peppol: the access point, playground or
 * live (from the server configuration), the own Peppol identifier and the
 * registration of the company, with the link the owner must open to verify.
 */
export function PeppolSetupPanel() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [setup, setSetup] = React.useState<PeppolSetup | null>(null);
    const [link, setLink] = React.useState<string | null>(null);
    const [busy, setBusy] = React.useState(false);

    useEffect(() => {
        let active = true;
        dispatch(peppolStatus({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setSetup(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);

    const register = async () => {
        setBusy(true);
        const result = await dispatch(registerCompany({})).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setLink(data.verification_url ?? null);
                setSetup((previous) =>
                    previous
                        ? { ...previous, company_registered: true }
                        : previous,
                );
                toast.add({
                    type: "success",
                    title: t("peppol.registered"),
                });
            },
        });
    };

    if (setup === null)
        return (
            <p className="text-sm text-muted-foreground">
                {t("peppol.not_available")}
            </p>
        );

    const verification = link ?? setup.verification_url ?? null;
    return (
        <div className="space-y-2 text-sm" data-testid="peppol-setup">
            <div className="flex flex-wrap items-center gap-2">
                <span>{t("peppol.provider")}:</span>
                <span className="font-medium">
                    {setup.provider || t("peppol.no_provider")}
                </span>
                {setup.provider ? (
                    <Badge
                        variant={setup.playground ? "secondary" : "default"}
                        data-testid="peppol-mode"
                    >
                        {setup.playground
                            ? t("peppol.playground")
                            : t("peppol.live")}
                    </Badge>
                ) : null}
            </div>
            <div className="flex flex-wrap items-center gap-2">
                <span>{t("peppol.own_id")}:</span>
                <span className="font-mono">
                    {setup.own_peppol_id || t("peppol.own_id_missing")}
                </span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
                <span>{t("peppol.company")}:</span>
                <span>
                    {setup.company_registered
                        ? t("peppol.company_registered")
                        : t("peppol.company_not_registered")}
                </span>
                {setup.provider && !setup.company_registered ? (
                    <Can module="peppol" action="administer">
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={() => void register()}
                        >
                            {t("peppol.register")}
                        </Button>
                    </Can>
                ) : null}
            </div>
            {verification ? (
                <p>
                    {t("peppol.verify_text")}{" "}
                    <a
                        className="underline"
                        href={verification}
                        target="_blank"
                        rel="noreferrer"
                    >
                        {t("peppol.verify_link")}
                    </a>
                </p>
            ) : null}
        </div>
    );
}
