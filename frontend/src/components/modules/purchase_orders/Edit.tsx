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
import { useNavigate, useParams } from "react-router";
import { Plus, Trash } from "lucide-react";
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
import { Textarea } from "@/components/ui/textarea";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { today } from "@/components/modules/accounting_shared/format";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import { taxTitle } from "@/components/modules/sales/document_helpers";
import type { DocumentTax } from "@/components/modules/sales/lib/schemas";
import {
    listTaxes,
    selectProducts,
} from "@/components/modules/sales/lib/slice";
import { getOrder, saveOrder, vendorPrice } from "./lib/api";
import { decimalToApi, lineNet, orderLink } from "./lib/helpers";
import type { FieldErrors, Order, OrderLineInput } from "./lib/schemas";

interface Line {
    key: number;
    product_id: string;
    description: string;
    quantity: string;
    unit_price: string;
    discount_percent: string;
    tax_id: string;
    planned_date: string;
}

let keys = 0;
const emptyLine = (tax: string): Line => ({
    key: ++keys,
    product_id: "",
    description: "",
    quantity: "1",
    unit_price: "",
    discount_percent: "",
    tax_id: tax,
    planned_date: "",
});

function lineOf(line: Order["lines"][number]): Line {
    return {
        key: ++keys,
        product_id: line.product_id ?? "",
        description: line.description,
        quantity: String(Number(line.quantity)),
        unit_price: String(Number(line.unit_price)),
        discount_percent:
            Number(line.discount_percent) === 0
                ? ""
                : String(Number(line.discount_percent)),
        tax_id: line.tax_id,
        planned_date: line.planned_date,
    };
}

/**
 * A request for quotation (Odoo Purchase > Orders > Requests for
 * Quotation > New): the vendor, the expected arrival and the lines; the
 * price of a product comes from the vendor pricelist.
 */
export default function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const suppliers = useSelectOptions(
        useCallback(
            () => dispatch(selectContacts({ role: "supplier" })).unwrap(),
            [dispatch],
        ),
    );
    const products = useSelectOptions(
        useCallback(() => dispatch(selectProducts({})).unwrap(), [dispatch]),
    );
    const [taxes, setTaxes] = React.useState<DocumentTax[]>([]);
    const [supplierId, setSupplierId] = React.useState("");
    const [orderDate, setOrderDate] = React.useState(today());
    const [plannedDate, setPlannedDate] = React.useState(today());
    const [reference, setReference] = React.useState("");
    const [notes, setNotes] = React.useState("");
    const [lines, setLines] = React.useState<Line[]>(() =>
        id === null ? [emptyLine("")] : [],
    );
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);
    const [busy, setBusy] = React.useState(false);
    const defaultTax = taxes.find((tax) => tax.is_default)?.id ?? "";

    useEffect(() => {
        dispatch(listTaxes({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setTaxes(
                            (data ?? []).filter(
                                (tax) => tax.status === "active",
                            ),
                        ),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        if (id === null) return;
        dispatch(getOrder({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setSupplierId(data.supplier_id);
                        setOrderDate(data.order_date);
                        setPlannedDate(data.planned_date);
                        setReference(data.vendor_reference);
                        setNotes(data.notes);
                        setLines(data.lines.map(lineOf));
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    const change = (key: number, patch: Partial<Line>) =>
        setLines((current) =>
            current.map((line) =>
                line.key === key ? { ...line, ...patch } : line,
            ),
        );

    /** The vendor price of the product for this quantity (Odoo onchange). */
    const proposePrice = async (
        line: Line,
        productId: string,
        quantity: string,
    ) => {
        if (supplierId === "" || productId === "") return;
        const result = await dispatch(
            vendorPrice({
                supplier_id: supplierId,
                product_id: productId,
                quantity: decimalToApi(quantity) || "1",
                date: orderDate,
            }),
        ).unwrap();
        if (result.kind !== "success") return;
        const proposal = result.data.data;
        change(line.key, {
            unit_price: String(Number(proposal.unit_price)),
            discount_percent:
                Number(proposal.discount_percent) === 0
                    ? ""
                    : String(Number(proposal.discount_percent)),
            planned_date: proposal.planned_date,
        });
    };

    const total = lines.reduce(
        (sum, line) =>
            sum +
            lineNet(line.quantity, line.unit_price, line.discount_percent),
        0,
    );

    const input = () => ({
        ...(id === null ? {} : { id }),
        supplier_id: supplierId,
        order_date: orderDate,
        planned_date: plannedDate,
        vendor_reference: reference,
        notes,
        lines: lines.map((line): OrderLineInput => ({
            product_id: line.product_id || null,
            description: line.description,
            quantity: decimalToApi(line.quantity),
            unit_price: decimalToApi(line.unit_price),
            discount_percent: decimalToApi(line.discount_percent),
            tax_id: line.tax_id || defaultTax || null,
            planned_date: line.planned_date || null,
            bill_policy: "",
        })),
    });

    const handleSave = async () => {
        if (supplierId === "") {
            setErrors({ supplier_id: t("purchase_orders.supplier_required") });
            return;
        }
        setBusy(true);
        const result = await dispatch(saveOrder({ input: input() })).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({ type: "success", title: t("common.saved") });
                void navigate(orderLink(data.id));
            },
            onFieldErrors: setErrors,
        });
    };

    const taxOptions = taxes.map((tax) => ({
        value: tax.id,
        title: taxTitle(tax),
    }));
    const lineErrors = (errors?.["line_errors"] ?? []) as (Record<
        string,
        string
    > | null)[];
    const fieldError = (key: string) =>
        typeof errors?.[key] === "string" ? (errors[key] as string) : null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {id === null
                        ? t("purchase_orders.new")
                        : t("purchase_orders.edit")}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <FieldGroup className="grid gap-4 md:grid-cols-2">
                    <Field>
                        <FieldLabel htmlFor="po-supplier">
                            {t("purchase_orders.supplier")}
                        </FieldLabel>
                        <OptionCombobox
                            id="po-supplier"
                            options={suppliers}
                            value={supplierId}
                            onChange={setSupplierId}
                            invalid={fieldError("supplier_id") !== null}
                        />
                        {fieldError("supplier_id") ? (
                            <p className="text-destructive text-sm">
                                {fieldError("supplier_id")}
                            </p>
                        ) : null}
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="po-reference">
                            {t("purchase_orders.vendor_reference")}
                        </FieldLabel>
                        <Input
                            id="po-reference"
                            value={reference}
                            onChange={(e) => setReference(e.target.value)}
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="po-date">
                            {t("purchase_orders.order_date")}
                        </FieldLabel>
                        <Input
                            id="po-date"
                            type="date"
                            value={orderDate}
                            onChange={(e) => setOrderDate(e.target.value)}
                        />
                    </Field>
                    <Field>
                        <FieldLabel htmlFor="po-planned">
                            {t("purchase_orders.planned_date")}
                        </FieldLabel>
                        <Input
                            id="po-planned"
                            type="date"
                            value={plannedDate}
                            onChange={(e) => setPlannedDate(e.target.value)}
                        />
                        {fieldError("planned_date") ? (
                            <p className="text-destructive text-sm">
                                {fieldError("planned_date")}
                            </p>
                        ) : null}
                    </Field>
                </FieldGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("purchase_orders.product")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.description")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.quantity")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.unit_price")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.discount")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.vat_rate")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.planned_date")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.net")}
                            </TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {lines.map((line, index) => {
                            const error = lineErrors[index] ?? null;
                            return (
                                <TableRow key={line.key}>
                                    <TableCell className="min-w-48">
                                        <OptionCombobox
                                            id={`po-product-${line.key}`}
                                            aria-label={t(
                                                "purchase_orders.product",
                                            )}
                                            options={products}
                                            value={line.product_id}
                                            onChange={(value) => {
                                                const title =
                                                    products.find(
                                                        (p) =>
                                                            p.value === value,
                                                    )?.title ?? "";
                                                change(line.key, {
                                                    product_id: value,
                                                    description:
                                                        line.description ||
                                                        title,
                                                });
                                                void proposePrice(
                                                    line,
                                                    value,
                                                    line.quantity,
                                                );
                                            }}
                                        />
                                    </TableCell>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "purchase_orders.description",
                                            )}
                                            value={line.description}
                                            aria-invalid={Boolean(
                                                error?.["description"],
                                            )}
                                            onChange={(e) =>
                                                change(line.key, {
                                                    description: e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "purchase_orders.quantity",
                                            )}
                                            className="w-20"
                                            inputMode="decimal"
                                            value={line.quantity}
                                            aria-invalid={Boolean(
                                                error?.["quantity"],
                                            )}
                                            onChange={(e) =>
                                                change(line.key, {
                                                    quantity: e.target.value,
                                                })
                                            }
                                            onBlur={() =>
                                                void proposePrice(
                                                    line,
                                                    line.product_id,
                                                    line.quantity,
                                                )
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "purchase_orders.unit_price",
                                            )}
                                            className="w-24"
                                            inputMode="decimal"
                                            value={line.unit_price}
                                            onChange={(e) =>
                                                change(line.key, {
                                                    unit_price: e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "purchase_orders.discount",
                                            )}
                                            className="w-16"
                                            inputMode="decimal"
                                            value={line.discount_percent}
                                            onChange={(e) =>
                                                change(line.key, {
                                                    discount_percent:
                                                        e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell className="min-w-36">
                                        <OptionSelect
                                            id={`po-tax-${line.key}`}
                                            aria-label={t(
                                                "purchase_orders.vat_rate",
                                            )}
                                            options={taxOptions}
                                            value={line.tax_id || defaultTax}
                                            onChange={(value) =>
                                                change(line.key, {
                                                    tax_id: value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "purchase_orders.planned_date",
                                            )}
                                            type="date"
                                            value={line.planned_date}
                                            onChange={(e) =>
                                                change(line.key, {
                                                    planned_date:
                                                        e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(
                                            lineNet(
                                                line.quantity,
                                                line.unit_price,
                                                line.discount_percent,
                                            ).toFixed(2),
                                        )}
                                        {error ? (
                                            <p className="text-destructive text-sm">
                                                {Object.values(error).join(" ")}
                                            </p>
                                        ) : null}
                                    </TableCell>
                                    <TableCell>
                                        <Button
                                            variant="ghost"
                                            size="icon"
                                            aria-label={t(
                                                "purchase_orders.remove_line",
                                            )}
                                            onClick={() =>
                                                setLines((current) =>
                                                    current.filter(
                                                        (l) =>
                                                            l.key !== line.key,
                                                    ),
                                                )
                                            }
                                        >
                                            <Trash />
                                        </Button>
                                    </TableCell>
                                </TableRow>
                            );
                        })}
                    </TableBody>
                </Table>
                <div className="flex items-center justify-between">
                    <Button
                        variant="outline"
                        onClick={() =>
                            setLines((current) => [
                                ...current,
                                emptyLine(defaultTax),
                            ])
                        }
                    >
                        <Plus />
                        {t("purchase_orders.add_line")}
                    </Button>
                    <p className="font-medium">
                        {t("purchase_orders.total_net")}:{" "}
                        {formatAmount(total.toFixed(2))}
                    </p>
                </div>
                <Field>
                    <FieldLabel htmlFor="po-notes">
                        {t("purchase_orders.notes")}
                    </FieldLabel>
                    <Textarea
                        id="po-notes"
                        value={notes}
                        onChange={(e) => setNotes(e.target.value)}
                    />
                </Field>
                <div className="flex gap-2">
                    <Button disabled={busy} onClick={() => void handleSave()}>
                        {t("common.save")}
                    </Button>
                    <Button variant="outline" onClick={() => void navigate(-1)}>
                        {t("common.cancel")}
                    </Button>
                </div>
            </CardContent>
        </Card>
    );
}
