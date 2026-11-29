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
import { get_resolved } from "@/components/modules/inventory/lib/slice.ts";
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
import type { InventoryResolved } from "@/components/modules/inventory/lib/interface.ts";
import { useNavigate } from "react-router";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { Link } from "lucide-react";
import ActivityFeed from "@/components/modules/activity_feed/ActivityFeed";
import Status from "./Status";
import { useAuth } from "@/hooks/use_auth";
import { useTranslation } from "react-i18next";

export default function View() {
    const { t } = useTranslation();
    const [data, setData] = React.useState<InventoryResolved | null>(null);
    const dispatch = useAppDispatch();
    const params = useParams();
    const navigate = useNavigate();
    const { claims } = useAuth();

    useEffect(() => {
        if (typeof params["id"] === "string") {
            dispatch(get_resolved({ uuid: params["id"] })).then((response) => {
                if (get_resolved.fulfilled.match(response)) {
                    handleApiResult(response.payload, {
                        onSuccess: ({ data }) => {
                            if (data) setData(data);
                        },
                    });
                }
            });
        }
    }, [dispatch, params]);

    return (
        <>
            {data !== null ? (
                <>
                    <Card className={"max-w-3xl mx-auto"}>
                        <CardHeader>
                            <CardTitle>{t("nav.stock")}</CardTitle>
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
                                            {t("entity.product")}
                                        </TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/termek/reszletek/${data.product_id}`}
                                            >
                                                {data.product}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("entity.warehouse")}
                                        </TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/raktar/reszletek/${data.warehouse_id}`}
                                            >
                                                {data.warehouse}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("inventory.on_hand")}
                                        </TableCell>
                                        <TableCell>
                                            {data.quantity_on_hand}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("inventory.reserved")}
                                        </TableCell>
                                        <TableCell>
                                            {data.quantity_reserved}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("inventory.available")}
                                        </TableCell>
                                        <TableCell>
                                            {data.quantity_available}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("inventory.min_stock")}
                                        </TableCell>
                                        <TableCell>
                                            {data.minimum_stock ?? "-"}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("inventory.max_stock")}
                                        </TableCell>
                                        <TableCell>
                                            {data.maximum_stock ?? "-"}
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
                                            {t("common.currency")}
                                        </TableCell>
                                        <TableCell>{data.currency}</TableCell>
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
                        resourceType="inventory"
                    />
                </>
            ) : null}
        </>
    );
}
