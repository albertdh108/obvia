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
import { Link, useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableRow,
} from "@/components/ui/table.tsx";
import { useAuth } from "@/hooks/use_auth";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatDateLocal } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { get } from "./lib/slice";
import type { Account } from "./lib/schemas";
import { isFiche28150Box } from "./lib/schemas";
import { Can } from "@/components/modules/access/Can";

export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const { claims } = useAuth();
    const id = useParams()["id"];
    const [data, setData] = React.useState<Account | null>(null);
    const scheme = useCompanyPack()?.account_reference_scheme;

    useEffect(() => {
        if (typeof id !== "string") return;
        dispatch(get({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setData(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    if (data === null) return null;

    const rows: [string, React.ReactNode][] = [
        [t("accounts.code"), data.code],
        [t("common.name"), data.name],
        [
            t("accounts.allows_posting"),
            data.allows_posting ? t("common.yes") : t("common.no"),
        ],
        [
            t("accounts.fiche_28150_box"),
            isFiche28150Box(data.fiche_28150_box)
                ? t(`fiches_28150.box_${data.fiche_28150_box}`)
                : t("accounts.fiche_28150_none"),
        ],
        [
            t("common.status"),
            data.is_active ? t("common.active") : t("common.inactive"),
        ],
        ...(scheme || data.reference_code
            ? ([
                  [
                      scheme
                          ? t("accounts.reference_code_scheme", { scheme })
                          : t("accounts.reference_code"),
                      data.reference_code ?? "",
                  ],
              ] as [string, React.ReactNode][])
            : []),
        [t("common.created_by"), data.created_by ?? ""],
        [t("common.created_at"), formatDateLocal(data.created_at, claims?.tz)],
        [t("common.updated_at"), formatDateLocal(data.updated_at, claims?.tz)],
    ];

    return (
        <Card className="max-w-3xl mx-auto">
            <CardHeader>
                <CardTitle>{t("accounts.entity")}</CardTitle>
            </CardHeader>
            <CardContent>
                <Table>
                    <TableBody>
                        {rows.map(([label, value]) => (
                            <TableRow key={label}>
                                <TableCell>{label}</TableCell>
                                <TableCell>{value}</TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                <div className="mt-8 flex justify-between">
                    <Button variant="outline" onClick={() => navigate(-1)}>
                        {t("common.back")}
                    </Button>
                    <Button variant="outline" asChild>
                        <Can module="accounting_reports" action="view">
                            <Link to={`/fokonyvi-karton?account_id=${data.id}`}>
                                {t("nav.general_ledger")}
                            </Link>
                        </Can>
                    </Button>
                </div>
            </CardContent>
        </Card>
    );
}
