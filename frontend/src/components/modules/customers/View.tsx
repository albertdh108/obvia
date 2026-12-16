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

import { useParams } from "react-router";
import React, { useEffect } from "react";
import { useAppDispatch } from "@/store/hooks.ts";
import { get_full } from "@/components/modules/customers/lib/slice.ts";
import { type CustomerFull } from "@/components/modules/customers/lib/interface.ts";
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
import { useNavigate } from "react-router";
import ActivityFeed from "@/components/modules/activity_feed/ActivityFeed";
import Status from "./Status";
import Type from "./Type";
import { useAuth } from "@/hooks/use_auth";
import AddressView from "@/components/modules/address/AddressView";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useTranslation } from "react-i18next";
import { formatVatNumber } from "@/lib/vat_number";
import { CustomerPeppolRows } from "@/components/modules/peppol/CustomerPeppolRows";
import OpenItems from "@/components/modules/opening_balances/OpenItems";
import BeneficiaryRows from "@/components/modules/fiches_28150/BeneficiaryRows";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";

export default function View() {
    const { t } = useTranslation();
    // Fiche 281.50 only for a company whose country pack has it.
    const ficheEnabled =
        useCompanyPack()?.reports.includes("fiches_28150") ?? false;
    const [data, setData] = React.useState<CustomerFull | null>(null);
    const dispatch = useAppDispatch();
    const params = useParams();
    const navigate = useNavigate();
    const { claims } = useAuth();

    useEffect(() => {
        if (typeof params["id"] === "string") {
            dispatch(get_full({ uuid: params["id"] }))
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
                            <CardTitle>{t("entity.customer")}</CardTitle>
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
                                            {t("common.type")}
                                        </TableCell>
                                        <TableCell>
                                            <Type type={data.customer_type} />
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.name")}
                                        </TableCell>
                                        <TableCell>{data.name}</TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("customers.contact_name")}
                                        </TableCell>
                                        <TableCell>
                                            {data.contact_name
                                                ? data.contact_name
                                                : "N/A"}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.email_address")}
                                        </TableCell>
                                        <TableCell>
                                            {data.email ?? "N/A"}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.phone")}
                                        </TableCell>
                                        <TableCell>
                                            {data.phone_number
                                                ? data.phone_number
                                                : "N/A"}
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("common.vat_number")}
                                        </TableCell>
                                        <TableCell>
                                            {formatVatNumber(data.vat_number) ||
                                                "N/A"}
                                        </TableCell>
                                    </TableRow>
                                    {data.registration_number ? (
                                        <TableRow>
                                            <TableCell>
                                                {t(
                                                    "common.registration_number",
                                                )}
                                            </TableCell>
                                            <TableCell>
                                                {data.registration_number}
                                            </TableCell>
                                        </TableRow>
                                    ) : null}
                                    {data.customer_type === "legal" ? (
                                        <CustomerPeppolRows
                                            customerId={data.id}
                                            initial={{
                                                peppol_id: data.peppol_id,
                                                on_peppol: data.on_peppol,
                                                peppol_checked_at:
                                                    data.peppol_checked_at,
                                            }}
                                            tz={claims?.tz}
                                        />
                                    ) : null}
                                    {data.is_supplier && ficheEnabled ? (
                                        <BeneficiaryRows customerId={data.id} />
                                    ) : null}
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
                                            {t("customers.billing_address")}
                                        </TableCell>
                                        <TableCell>
                                            <AddressView
                                                value={data.billing_address}
                                            />
                                        </TableCell>
                                    </TableRow>
                                    <TableRow>
                                        <TableCell>
                                            {t("customers.mailing_address")}
                                        </TableCell>
                                        <TableCell>
                                            <AddressView
                                                value={data.mailing_address}
                                            />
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
                    <OpenItems contactId={data.id} />
                    <ActivityFeed
                        resourceId={data.id}
                        resourceType="customers"
                    />
                </>
            ) : null}
        </>
    );
}
