/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import { NavLink, Link, useParams } from "react-router";
import React, { useEffect } from "react";
import { useAppDispatch } from "@/store/hooks.ts";
import { get_resolved } from "@/components/modules/worksheets/lib/slice.ts";
import {
    Table,
    TableBody,
    TableCell,
    TableRow,
} from "@/components/ui/table.tsx";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Button } from "@/components/ui";
import { formatDateLocal, formatNumber } from "@/lib/utils.ts";
import type { WorksheetResolved } from "@/components/modules/worksheets/lib/interface.ts";
import { useNavigate } from "react-router";
import { Plus } from "lucide-react";
import { Link as LinkIcon } from "lucide-react";
import ActivityFeed from "@/components/modules/activity_feed/ActivityFeed";
import { useAuth } from "@/hooks/use_auth";
import { ButtonGroup } from "@/components/ui/button-group";
import { handleApiResult } from "@/lib/api/handleApiResult";
import Status from "@/components/modules/worksheets/Status";
import { useTranslation } from "react-i18next";
import { Can } from "@/components/modules/access/Can";

export default function View() {
    const { t } = useTranslation();
    const [data, setData] = React.useState<WorksheetResolved | null>(null);
    const dispatch = useAppDispatch();
    const params = useParams();
    const navigate = useNavigate();
    const { claims } = useAuth();

    useEffect(() => {
        if (typeof params["id"] === "string") {
            dispatch(get_resolved({ uuid: params["id"] }))
                .unwrap()
                .then((result) => {
                    handleApiResult(result, {
                        onSuccess: ({ data }) => {
                            if (typeof data !== "undefined") {
                                setData(data);
                            }
                        },
                    });
                });
        }
    }, [dispatch, params]);

    return (
        <>
            {data !== null ? (
                <>
                    <Card className={"max-w-3xl mx-auto"}>
                        <CardHeader>
                            <CardTitle>{t("entity.worksheet")}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <Table>
                                <TableBody>
                                    <TableRow>
                                        <TableCell>{t("common.id")}</TableCell>
                                        <TableCell>{data.display_id}</TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.description")}
                                        </TableCell>
                                        <TableCell>
                                            {data.description ?? ""}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("entity.customer")}
                                        </TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/vevo/reszletek/${data.customer_id}`}
                                            >
                                                {data.customer}{" "}
                                                <LinkIcon
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("worksheets.net_material")}
                                        </TableCell>
                                        <TableCell>
                                            {formatNumber(
                                                data.net_material_cost,
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("worksheets.gross_material")}
                                        </TableCell>
                                        <TableCell>
                                            {formatNumber(
                                                data.gross_material_cost,
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("worksheets.net_labour")}
                                        </TableCell>
                                        <TableCell>
                                            {formatNumber(data.net_work_cost)}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("worksheets.gross_labour")}
                                        </TableCell>
                                        <TableCell>
                                            {formatNumber(data.gross_work_cost)}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.status")}
                                        </TableCell>
                                        <TableCell>
                                            <Status status={data.status} />
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.created_by")}
                                        </TableCell>
                                        <TableCell>{data.created_by}</TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.created_at")}
                                        </TableCell>
                                        <TableCell>
                                            {formatDateLocal(
                                                data.created_at,
                                                claims?.tz,
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.updated_at")}
                                        </TableCell>
                                        <TableCell>
                                            {formatDateLocal(
                                                data.updated_at,
                                                claims?.tz,
                                            )}
                                        </TableCell>
                                    </TableRow>
                                </TableBody>
                            </Table>
                            <ButtonGroup
                                orientation="responsive"
                                className="mt-5"
                            >
                                <Can module="work" action="create">
                                    <Button variant="outline" asChild>
                                        <Link
                                            to={`/munkalap/${data.id}/feladat/letrehozas`}
                                        >
                                            <Plus />{" "}
                                            {t("worksheets.add_labour")}
                                        </Link>
                                    </Button>
                                </Can>
                                <Can module="stock" action="create">
                                    <Button variant="outline" asChild>
                                        <Link
                                            to={`/munkalap/${data.id}/raktarkeszlet-mozgas/letrehozas`}
                                        >
                                            <Plus />{" "}
                                            {t("worksheets.add_material")}
                                        </Link>
                                    </Button>
                                </Can>
                            </ButtonGroup>{" "}
                            <div className="mt-8">
                                <Button
                                    className="mr-3"
                                    type="submit"
                                    variant="outline"
                                    onClick={() => navigate(-1)}
                                >
                                    {t("common.back")}
                                </Button>
                            </div>
                        </CardContent>
                    </Card>
                    <ActivityFeed
                        resourceId={data.id}
                        resourceType="worksheets"
                    />
                </>
            ) : null}
        </>
    );
}
