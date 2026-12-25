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

import React, { useCallback, useEffect } from "react";
import { Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { useCan } from "@/components/modules/access/lib/use_access";
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import { selectProducts } from "@/components/modules/sales/lib/slice";
import { formatNumber } from "@/components/modules/stock_valuation/lib/helpers";
import { deletePrice, listPrices, savePrice } from "./lib/api";
import { decimalToApi } from "./lib/helpers";
import type { FieldErrors, SupplierPrice } from "./lib/schemas";

const EMPTY = {
    supplier_id: "",
    product_id: "",
    vendor_code: "",
    min_qty: "",
    price: "",
    discount_percent: "",
    date_start: "",
    date_end: "",
    delay_days: "",
};

/**
 * The vendor pricelists (Odoo Purchase > Configuration > Vendor
 * Pricelists): per vendor and product a price from a minimum quantity,
 * valid between two dates, with the vendor's delay.
 */
export default function SupplierPrices() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canUpdate = useCan("purchase_orders", "update");
    const canDelete = useCan("purchase_orders", "delete");
    const suppliers = useSelectOptions(
        useCallback(
            () => dispatch(selectContacts({ role: "supplier" })).unwrap(),
            [dispatch],
        ),
    );
    const products = useSelectOptions(
        useCallback(() => dispatch(selectProducts({})).unwrap(), [dispatch]),
    );
    const [prices, setPrices] = React.useState<SupplierPrice[]>([]);
    const [form, setForm] = React.useState(EMPTY);
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);

    const load = useCallback(() => {
        dispatch(listPrices({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setPrices(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const save = async () => {
        const result = await dispatch(
            savePrice({
                input: {
                    supplier_id: form.supplier_id,
                    product_id: form.product_id,
                    vendor_code: form.vendor_code,
                    min_qty: decimalToApi(form.min_qty),
                    price: decimalToApi(form.price),
                    discount_percent: decimalToApi(form.discount_percent),
                    date_start: form.date_start || null,
                    date_end: form.date_end || null,
                    delay_days:
                        form.delay_days === "" ? null : Number(form.delay_days),
                },
            }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                setForm(EMPTY);
                setErrors(null);
                load();
            },
            onFieldErrors: setErrors,
        });
    };

    const remove = async (id: string) => {
        const result = await dispatch(deletePrice({ id })).unwrap();
        handleApiResult(result, { onSuccess: load });
    };

    const set = (key: keyof typeof EMPTY) => (value: string) =>
        setForm((current) => ({ ...current, [key]: value }));
    const error = (key: string) =>
        typeof errors?.[key] === "string" ? (
            <p className="text-destructive text-sm">{errors[key] as string}</p>
        ) : null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.supplier_prices")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                {canUpdate ? (
                    <FieldGroup className="grid gap-4 md:grid-cols-3">
                        <Field>
                            <FieldLabel htmlFor="sp-supplier">
                                {t("purchase_orders.supplier")}
                            </FieldLabel>
                            <OptionCombobox
                                id="sp-supplier"
                                options={suppliers}
                                value={form.supplier_id}
                                onChange={set("supplier_id")}
                            />
                            {error("supplier_id")}
                        </Field>
                        <Field>
                            <FieldLabel htmlFor="sp-product">
                                {t("purchase_orders.product")}
                            </FieldLabel>
                            <OptionCombobox
                                id="sp-product"
                                options={products}
                                value={form.product_id}
                                onChange={set("product_id")}
                            />
                            {error("product_id")}
                        </Field>
                        <Field>
                            <FieldLabel htmlFor="sp-code">
                                {t("purchase_orders.vendor_code")}
                            </FieldLabel>
                            <Input
                                id="sp-code"
                                value={form.vendor_code}
                                onChange={(e) =>
                                    set("vendor_code")(e.target.value)
                                }
                            />
                        </Field>
                        {(
                            [
                                ["min_qty", "purchase_orders.min_qty"],
                                ["price", "purchase_orders.unit_price"],
                                [
                                    "discount_percent",
                                    "purchase_orders.discount",
                                ],
                                ["delay_days", "purchase_orders.delay_days"],
                            ] as const
                        ).map(([key, label]) => (
                            <Field key={key}>
                                <FieldLabel htmlFor={`sp-${key}`}>
                                    {t(label)}
                                </FieldLabel>
                                <Input
                                    id={`sp-${key}`}
                                    inputMode="decimal"
                                    value={form[key]}
                                    onChange={(e) => set(key)(e.target.value)}
                                />
                                {error(key)}
                            </Field>
                        ))}
                        <Field>
                            <FieldLabel htmlFor="sp-start">
                                {t("purchase_orders.date_start")}
                            </FieldLabel>
                            <Input
                                id="sp-start"
                                type="date"
                                value={form.date_start}
                                onChange={(e) =>
                                    set("date_start")(e.target.value)
                                }
                            />
                        </Field>
                        <Field>
                            <FieldLabel htmlFor="sp-end">
                                {t("purchase_orders.date_end")}
                            </FieldLabel>
                            <Input
                                id="sp-end"
                                type="date"
                                value={form.date_end}
                                onChange={(e) =>
                                    set("date_end")(e.target.value)
                                }
                            />
                            {error("date_end")}
                        </Field>
                        <div className="flex items-end">
                            <Button onClick={() => void save()}>
                                {t("common.save")}
                            </Button>
                        </div>
                    </FieldGroup>
                ) : null}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("purchase_orders.supplier")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.product")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.vendor_code")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.min_qty")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.unit_price")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.validity")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.delay_days")}
                            </TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {prices.map((price) => (
                            <TableRow key={price.id}>
                                <TableCell>{price.supplier_name}</TableCell>
                                <TableCell>{price.product_name}</TableCell>
                                <TableCell>{price.vendor_code}</TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(price.min_qty)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(price.price, 4)}
                                </TableCell>
                                <TableCell>
                                    {formatDate(price.date_start)} -{" "}
                                    {formatDate(price.date_end)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {price.delay_days}
                                </TableCell>
                                <TableCell>
                                    {canDelete ? (
                                        <Button
                                            variant="ghost"
                                            size="icon"
                                            aria-label={t("common.delete")}
                                            onClick={() =>
                                                void remove(price.id)
                                            }
                                        >
                                            <Trash />
                                        </Button>
                                    ) : null}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    );
}
