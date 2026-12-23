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
import { get_resolved } from "@/components/modules/inventory_movements/lib/slice.ts";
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
import type { InventoryMovementResolved } from "@/components/modules/inventory_movements/lib/interface.ts";
import { useNavigate } from "react-router";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { Link } from "lucide-react";
import ActivityFeed from "@/components/modules/activity_feed/ActivityFeed";
import { useAuth } from "@/hooks/use_auth";
import MovementType from "@/components/modules/inventory_movements/MovementType";
import { useTranslation } from "react-i18next";
import { useCan } from "@/components/modules/access/lib/use_access";

export default function View() {
    const { t } = useTranslation();
    // The price of a movement is its cost: only for who may see purchase
    // invoices (decision 26); the server leaves it out for the others.
    const showCost = useCan("purchase_invoices", "view");
    const [data, setData] = React.useState<InventoryMovementResolved | null>(
        null,
    );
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
                            if (data) setData(data);
                        },
                    });
                })
                .catch(() => undefined);
        }
    }, [dispatch, params]);

    return (
        <>
            {data !== null ? (
                <>
                    <Card className={"max-w-3xl mx-auto"}>
                        <CardHeader>
                            <CardTitle>
                                {t("inventory_movements.details_title")}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <Table>
                                <TableBody>
                                    <TableRow>
                                        <TableCell>{t("common.id")}</TableCell>
                                        <TableCell>{data.id}</TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>{t("nav.stock")}</TableCell>
                                        <TableCell>
                                            <NavLink
                                                to={`/raktarkeszlet/reszletek/${data.inventory_id}`}
                                            >
                                                {data.inventory_id}{" "}
                                                <Link
                                                    size={15}
                                                    className="inline"
                                                />
                                            </NavLink>
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.type")}
                                        </TableCell>
                                        <TableCell>
                                            <MovementType
                                                movementType={
                                                    data.movement_type
                                                }
                                            />
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.quantity")}
                                        </TableCell>
                                        <TableCell>
                                            {parseFloat(data.quantity)
                                                ? Math.abs(
                                                      parseFloat(data.quantity),
                                                  )
                                                : "N/A"}
                                        </TableCell>
                                    </TableRow>
                                    {showCost && (
                                        <>
                                            <TableRow>
                                                <TableCell>
                                                    {t(
                                                        "inventory_movements.unit_price",
                                                    )}
                                                </TableCell>
                                                <TableCell>
                                                    {data.unit_price ?? "N/A"}
                                                </TableCell>
                                            </TableRow>
                                            <TableRow>
                                                <TableCell>
                                                    {t(
                                                        "inventory_movements.amount",
                                                    )}
                                                </TableCell>
                                                <TableCell>
                                                    {data.total_price ?? "N/A"}
                                                </TableCell>
                                            </TableRow>
                                        </>
                                    )}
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
                                            {t(
                                                "inventory_movements.movement_date",
                                            )}
                                        </TableCell>
                                        <TableCell>
                                            {formatDateLocal(
                                                data.movement_date,
                                                claims?.tz,
                                            )}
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
                                    {data.reference_type && (
                                        <TableRow>
                                            <TableCell>
                                                {t("common.reference_type")}
                                            </TableCell>
                                            <TableCell>
                                                {data.reference_type}
                                            </TableCell>
                                        </TableRow>
                                    )}
                                    {data.reference_id && (
                                        <TableRow>
                                            <TableCell>
                                                {t("common.reference_id")}
                                            </TableCell>
                                            <TableCell>
                                                {data.reference_id}
                                            </TableCell>
                                        </TableRow>
                                    )}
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
                        resourceType="inventory_movements"
                    />
                </>
            ) : null}
        </>
    );
}
