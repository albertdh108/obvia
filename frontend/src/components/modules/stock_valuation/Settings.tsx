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
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input, Label } from "@/components/ui";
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
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import {
    categories as loadCategories,
    closing,
    closings as loadClosings,
    deleteCategory,
    opening,
    openingProposal,
    products as loadProducts,
    saveCategory,
    saveProduct,
    saveSettings,
    settings as loadSettings,
} from "./lib/api";
import {
    COST_METHODS,
    VALUATIONS,
    type Category,
    type CategoryInput,
    type Closing,
    type OpeningLine,
    type ProductValuation,
    type Settings,
} from "./lib/schemas";
import { enumOptions, formatNumber, formatMoney } from "./lib/helpers";

const NEW_CATEGORY: CategoryInput = {
    id: null,
    name: "",
    cost_method: "fifo",
    valuation: "periodic",
    stock_account_id: null,
    input_account_id: null,
    output_account_id: null,
    is_default: false,
};

function toInput(category: Category): CategoryInput {
    return {
        id: category.id,
        name: category.name,
        cost_method: category.cost_method,
        valuation: category.valuation,
        stock_account_id: category.stock_account_id ?? null,
        input_account_id: category.input_account_id ?? null,
        output_account_id: category.output_account_id ?? null,
        is_default: category.is_default,
    };
}

/**
 * The set-up of the valuation (Odoo: the product categories with their
 * costing method, inventory valuation and accounts; the opening stock;
 * the closing entry of a manual valuation).
 */
export default function StockValuationSettings() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("stock_valuation", "administer");
    const updates = useCan("stock_valuation", "update");
    const posts = useCan("stock_valuation", "post");
    const closes = useCan("stock_valuation", "close");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const [settings, setSettings] = React.useState<Settings | null>(null);
    const [startDate, setStartDate] = React.useState("");
    const [journalId, setJournalId] = React.useState("");
    const [categories, setCategories] = React.useState<Category[]>([]);
    const [editing, setEditing] = React.useState<CategoryInput | null>(null);
    const [products, setProducts] = React.useState<ProductValuation[]>([]);
    const [openingLines, setOpeningLines] = React.useState<OpeningLine[]>([]);
    const [bookOpening, setBookOpening] = React.useState(true);
    const [closingList, setClosingList] = React.useState<Closing[]>([]);
    const [closingDate, setClosingDate] = React.useState(today());

    const reload = useCallback(() => {
        dispatch(loadSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setSettings(data);
                        setStartDate(data.start_date ?? "");
                        setJournalId(data.journal_id ?? "");
                    },
                }),
            )
            .catch(() => undefined);
        dispatch(loadCategories({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setCategories(data),
                }),
            )
            .catch(() => undefined);
        dispatch(loadProducts({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setProducts(data),
                }),
            )
            .catch(() => undefined);
        dispatch(openingProposal({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setOpeningLines(
                            data.filter((line) => !line.already_opened),
                        ),
                }),
            )
            .catch(() => undefined);
        dispatch(loadClosings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setClosingList(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        reload();
    }, [reload]);

    const saved = () => {
        toast.add({ type: "success", title: t("stock_valuation.saved") });
        reload();
    };

    const submitSettings = () => {
        dispatch(
            saveSettings({
                start_date: startDate === "" ? null : startDate,
                journal_id: journalId === "" ? null : journalId,
            }),
        )
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const submitCategory = () => {
        if (editing === null) return;
        dispatch(saveCategory({ input: editing }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        setEditing(null);
                        saved();
                    },
                }),
            )
            .catch(() => undefined);
    };

    const removeCategory = (id: string) => {
        if (!window.confirm(t("stock_valuation.confirm_delete"))) return;
        dispatch(deleteCategory({ id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const changeProduct = (
        product: ProductValuation,
        change: Partial<ProductValuation>,
    ) => {
        const next = { ...product, ...change };
        dispatch(
            saveProduct({
                product_id: next.product_id,
                category_id: next.category_id ?? null,
                cost: next.cost,
                weight: next.weight,
                volume: next.volume,
            }),
        )
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const submitOpening = () => {
        dispatch(
            opening({
                lines: openingLines
                    .filter((line) => Number(line.quantity) > 0)
                    .map((line) => ({
                        product_id: line.product_id,
                        quantity: line.quantity,
                        unit_cost: line.cost,
                    })),
                book: bookOpening,
            }),
        )
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const submitClosing = () => {
        dispatch(closing({ date: closingDate }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const categoryOptions = categories.map((c) => ({
        value: c.id,
        title: c.name,
    }));
    const accountField = (
        key: "stock_account_id" | "input_account_id" | "output_account_id",
    ) =>
        editing === null ? null : (
            <div className="space-y-1">
                <Label htmlFor={key}>{t(`stock_valuation.${key}`)}</Label>
                <OptionCombobox
                    id={key}
                    options={accounts}
                    value={editing[key] ?? ""}
                    onChange={(value) =>
                        setEditing({
                            ...editing,
                            [key]: value === "" ? null : value,
                        })
                    }
                />
            </div>
        );

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader>
                    <CardTitle>{t("stock_valuation.settings_title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    <p className="text-sm text-muted-foreground">
                        {t("stock_valuation.settings_help")}
                    </p>
                    <div className="grid gap-4 md:grid-cols-2">
                        <div className="space-y-1">
                            <Label htmlFor="start-date">
                                {t("stock_valuation.start_date")}
                            </Label>
                            <Input
                                id="start-date"
                                type="date"
                                value={startDate}
                                disabled={!administers || settings?.has_layers}
                                onChange={(e) => setStartDate(e.target.value)}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="journal">
                                {t("stock_valuation.journal")}
                            </Label>
                            <OptionSelect
                                id="journal"
                                options={journals}
                                value={journalId}
                                onChange={setJournalId}
                            />
                        </div>
                    </div>
                    {settings !== null ? (
                        <p className="text-sm">
                            {t("stock_valuation.pending", {
                                movements: settings.pending_movements,
                                entries: settings.waiting_entries,
                            })}
                        </p>
                    ) : null}
                    {administers ? (
                        <Button onClick={submitSettings}>
                            {t("stock_valuation.save")}
                        </Button>
                    ) : null}
                </CardContent>
            </Card>

            <Card>
                <CardHeader className="flex flex-row items-center justify-between gap-2">
                    <CardTitle>
                        {t("stock_valuation.categories_title")}
                    </CardTitle>
                    {administers ? (
                        <Button
                            variant="outline"
                            onClick={() => setEditing({ ...NEW_CATEGORY })}
                        >
                            {t("stock_valuation.new_category")}
                        </Button>
                    ) : null}
                </CardHeader>
                <CardContent className="space-y-4">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("stock_valuation.name")}
                                </TableHead>
                                <TableHead>
                                    {t("stock_valuation.cost_method")}
                                </TableHead>
                                <TableHead>
                                    {t("stock_valuation.valuation")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.product_count")}
                                </TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {categories.map((category) => (
                                <TableRow key={category.id}>
                                    <TableCell>
                                        {category.name}
                                        {category.is_default
                                            ? ` (${t("stock_valuation.default")})`
                                            : ""}
                                    </TableCell>
                                    <TableCell>
                                        {t(
                                            `stock_valuation.method.${category.cost_method}`,
                                            {
                                                defaultValue:
                                                    category.cost_method,
                                            },
                                        )}
                                    </TableCell>
                                    <TableCell>
                                        {t(
                                            `stock_valuation.valuation_kind.${category.valuation}`,
                                            {
                                                defaultValue:
                                                    category.valuation,
                                            },
                                        )}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {category.product_count}
                                    </TableCell>
                                    <TableCell className="space-x-2 text-right">
                                        {administers ? (
                                            <>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setEditing(
                                                            toInput(category),
                                                        )
                                                    }
                                                >
                                                    {t("stock_valuation.edit")}
                                                </Button>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        removeCategory(
                                                            category.id,
                                                        )
                                                    }
                                                >
                                                    {t(
                                                        "stock_valuation.delete",
                                                    )}
                                                </Button>
                                            </>
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {editing !== null ? (
                        <div className="grid gap-4 rounded-md border p-4 md:grid-cols-2">
                            <div className="space-y-1">
                                <Label htmlFor="category-name">
                                    {t("stock_valuation.name")}
                                </Label>
                                <Input
                                    id="category-name"
                                    value={editing.name}
                                    onChange={(e) =>
                                        setEditing({
                                            ...editing,
                                            name: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="cost-method">
                                    {t("stock_valuation.cost_method")}
                                </Label>
                                <OptionSelect
                                    id="cost-method"
                                    options={enumOptions(COST_METHODS, (k) =>
                                        t(`stock_valuation.method.${k}`),
                                    )}
                                    value={editing.cost_method}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            cost_method: value,
                                        })
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="valuation">
                                    {t("stock_valuation.valuation")}
                                </Label>
                                <OptionSelect
                                    id="valuation"
                                    options={enumOptions(VALUATIONS, (k) =>
                                        t(
                                            `stock_valuation.valuation_kind.${k}`,
                                        ),
                                    )}
                                    value={editing.valuation}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            valuation: value,
                                        })
                                    }
                                />
                            </div>
                            {accountField("stock_account_id")}
                            {accountField("input_account_id")}
                            {accountField("output_account_id")}
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="is-default"
                                    checked={editing.is_default}
                                    onCheckedChange={(checked) =>
                                        setEditing({
                                            ...editing,
                                            is_default: checked === true,
                                        })
                                    }
                                />
                                <Label htmlFor="is-default">
                                    {t("stock_valuation.default")}
                                </Label>
                            </div>
                            <div className="flex gap-2 md:col-span-2">
                                <Button onClick={submitCategory}>
                                    {t("stock_valuation.save")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setEditing(null)}
                                >
                                    {t("stock_valuation.cancel")}
                                </Button>
                            </div>
                        </div>
                    ) : null}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>{t("stock_valuation.products_title")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("stock_valuation.product")}
                                </TableHead>
                                <TableHead>
                                    {t("stock_valuation.category")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.cost")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.weight")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.volume")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("stock_valuation.value")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {products.map((product) => (
                                <TableRow key={product.product_id}>
                                    <TableCell>
                                        {product.product_name}
                                    </TableCell>
                                    <TableCell className="min-w-48">
                                        {updates ? (
                                            <OptionSelect
                                                id={`category-${product.product_id}`}
                                                options={categoryOptions}
                                                value={
                                                    product.category_id ?? ""
                                                }
                                                onChange={(value) =>
                                                    changeProduct(product, {
                                                        category_id: value,
                                                    })
                                                }
                                            />
                                        ) : (
                                            (product.category_name ?? "")
                                        )}
                                    </TableCell>
                                    {(
                                        ["cost", "weight", "volume"] as const
                                    ).map((field) => (
                                        <TableCell
                                            key={field}
                                            className="text-right"
                                        >
                                            {updates &&
                                            (field !== "cost" ||
                                                product.cost_method ===
                                                    "standard") ? (
                                                <Input
                                                    aria-label={t(
                                                        `stock_valuation.${field}`,
                                                    )}
                                                    className="w-28 text-right"
                                                    defaultValue={
                                                        product[field]
                                                    }
                                                    onBlur={(e) => {
                                                        if (
                                                            e.target.value !==
                                                            product[field]
                                                        ) {
                                                            changeProduct(
                                                                product,
                                                                {
                                                                    [field]:
                                                                        e.target
                                                                            .value,
                                                                },
                                                            );
                                                        }
                                                    }}
                                                />
                                            ) : (
                                                formatNumber(
                                                    product[field],
                                                    field === "cost" ? 4 : 3,
                                                )
                                            )}
                                        </TableCell>
                                    ))}
                                    <TableCell className="text-right">
                                        {formatNumber(product.quantity)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatMoney(product.value)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            {posts && openingLines.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>
                            {t("stock_valuation.opening_title")}
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <p className="text-sm text-muted-foreground">
                            {t("stock_valuation.opening_help")}
                        </p>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("stock_valuation.product")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.quantity")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.unit_cost")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {openingLines.map((line, index) => (
                                    <TableRow key={line.product_id}>
                                        <TableCell>
                                            {line.product_name}
                                        </TableCell>
                                        {(["quantity", "cost"] as const).map(
                                            (field) => (
                                                <TableCell
                                                    key={field}
                                                    className="text-right"
                                                >
                                                    <Input
                                                        aria-label={t(
                                                            field === "cost"
                                                                ? "stock_valuation.unit_cost"
                                                                : "stock_valuation.quantity",
                                                        )}
                                                        className="w-28 text-right"
                                                        value={line[field]}
                                                        onChange={(e) =>
                                                            setOpeningLines(
                                                                openingLines.map(
                                                                    (l, i) =>
                                                                        i ===
                                                                        index
                                                                            ? {
                                                                                  ...l,
                                                                                  [field]:
                                                                                      e
                                                                                          .target
                                                                                          .value,
                                                                              }
                                                                            : l,
                                                                ),
                                                            )
                                                        }
                                                    />
                                                </TableCell>
                                            ),
                                        )}
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                        <div className="flex items-center gap-2">
                            <Checkbox
                                id="book-opening"
                                checked={bookOpening}
                                onCheckedChange={(checked) =>
                                    setBookOpening(checked === true)
                                }
                            />
                            <Label htmlFor="book-opening">
                                {t("stock_valuation.opening_book")}
                            </Label>
                        </div>
                        <Button onClick={submitOpening}>
                            {t("stock_valuation.opening_submit")}
                        </Button>
                    </CardContent>
                </Card>
            ) : null}

            <Card>
                <CardHeader>
                    <CardTitle>{t("stock_valuation.closings_title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    <p className="text-sm text-muted-foreground">
                        {t("stock_valuation.closing_help")}
                    </p>
                    {closingList.length > 0 ? (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("stock_valuation.date")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("stock_valuation.booked_before")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {closingList.map((c) => (
                                    <TableRow key={c.closing_date}>
                                        <TableCell>
                                            {formatDate(c.closing_date)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(c.stock_value)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(c.booked_before)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    ) : null}
                    {closes ? (
                        <div className="flex items-end gap-2">
                            <div className="space-y-1">
                                <Label htmlFor="closing-date">
                                    {t("stock_valuation.date")}
                                </Label>
                                <Input
                                    id="closing-date"
                                    type="date"
                                    value={closingDate}
                                    onChange={(e) =>
                                        setClosingDate(e.target.value)
                                    }
                                />
                            </div>
                            <Button onClick={submitClosing}>
                                {t("stock_valuation.closing_submit")}
                            </Button>
                        </div>
                    ) : null}
                </CardContent>
            </Card>
        </div>
    );
}
