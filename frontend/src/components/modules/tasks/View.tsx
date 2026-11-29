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

import { NavLink, useParams } from "react-router";
import React, { useEffect } from "react";
import { useAppDispatch } from "@/store/hooks.ts";
import { get_resolved } from "@/components/modules/tasks/lib/slice.ts";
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
import { formatDateLocal } from "@/lib/utils.ts";
import type { TaskResolved } from "@/components/modules/tasks/lib/interface.ts";
import { useNavigate } from "react-router";
import { Link } from "lucide-react";
import ActivityFeed from "@/components/modules/activity_feed/ActivityFeed";
import Status from "@/components/modules/tasks/Status";
import Priority from "@/components/modules/tasks/Priority";
import { useAuth } from "@/hooks/use_auth";
import { Badge } from "@/components/ui/badge";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useTranslation } from "react-i18next";

export default function View() {
    const { t } = useTranslation();
    const [data, setData] = React.useState<TaskResolved | null>(null);
    const dispatch = useAppDispatch();
    const params = useParams();
    const navigate = useNavigate();
    const { claims } = useAuth();

    useEffect(() => {
        if (typeof params["id"] === "string") {
            dispatch(get_resolved({ uuid: params["id"] }))
                .unwrap()
                .then(async (result) => {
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
                            <CardTitle>{t("entity.task")}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <Table>
                                <TableBody>
                                    <TableRow>
                                        <TableCell>{t("common.id")}</TableCell>
                                        <TableCell>{data.id}</TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("entity.worksheet")}
                                        </TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/munkalap/reszletek/${data.worksheet_id}`}
                                            >
                                                {data.worksheet}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("entity.service")}
                                        </TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/szolgaltatas/reszletek/${data.service_id}`}
                                            >
                                                {data.service}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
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
                                            {t("common.currency")}
                                        </TableCell>
                                        <TableCell>
                                            <Badge variant="secondary">
                                                {data.currency_code}
                                            </Badge>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("tasks.work_hours")}
                                        </TableCell>
                                        <TableCell>
                                            {data.quantity ?? ""}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.price")}
                                        </TableCell>
                                        <TableCell>
                                            {data.price ?? ""}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>{t("entity.tax")}</TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/ado/reszletek/${data.tax_id}`}
                                            >
                                                {data.tax}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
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
                                            {t("tasks.priority")}
                                        </TableCell>
                                        <TableCell>
                                            {data.priority ? (
                                                <Priority
                                                    priority={data.priority}
                                                />
                                            ) : (
                                                ""
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("tasks.due_date")}
                                        </TableCell>
                                        <TableCell>
                                            {formatDateLocal(
                                                data.due_date ?? "",
                                                claims?.tz,
                                            )}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.created_by")}
                                        </TableCell>
                                        <TableCell>
                                            {data.created_by} (
                                            {data.created_by_id})
                                        </TableCell>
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
                    <ActivityFeed resourceId={data.id} resourceType="tasks" />
                </>
            ) : null}
        </>
    );
}
