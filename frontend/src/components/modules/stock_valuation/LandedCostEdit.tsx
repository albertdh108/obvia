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
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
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
import {
    cancelLandedCost,
    deleteLandedCost,
    landedCost,
    landedCostReceipts,
    saveLandedCost,
    validateLandedCost,
} from "./lib/api";
import {
    SPLIT_METHODS,
    type LandedCost,
    type LandedCostLineInput,
    type Receipt,
} from "./lib/schemas";
import {
    enumOptions,
    formatNumber,
    statusVariant,
    formatMoney,
} from "./lib/helpers";
import { LANDED_COSTS_ROUTE } from "./LandedCostList";

const EMPTY_LINE: LandedCostLineInput = {
    description: "",
    amount: "",
    split_method: "equal",
    account_id: null,
};

/**
 * A landed cost (Odoo: Inventory > Operations > Landed Costs): cost lines
 * with a split method, the receipts they go to; Validate spreads them
 * over the receipts and posts the entry.
 */
export default function LandedCostEdit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const canSave = useCan("stock_valuation", "create");
    const canDelete = useCan("stock_valuation", "delete");
    const canCancel = useCan("stock_valuation", "update");
    const canPost = useCan("stock_valuation", "post");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const [record, setRecord] = React.useState<LandedCost | null>(null);
    const [costDate, setCostDate] = React.useState(today());
    const [description, setDescription] = React.useState("");
    const [lines, setLines] = React.useState<LandedCostLineInput[]>([
        { ...EMPTY_LINE },
    ]);
    const [chosen, setChosen] = React.useState<string[]>([]);
    const [receipts, setReceipts] = React.useState<Receipt[]>([]);

    const fill = useCallback((data: LandedCost) => {
        setRecord(data);
        setCostDate(data.cost_date);
        setDescription(data.description);
        setLines(
            data.lines.map((line) => ({
                description: line.description,
                amount: line.amount,
                split_method: line.split_method,
                account_id: line.account_id ?? null,
            })),
        );
        setChosen(data.receipts.map((receipt) => receipt.movement_id));
    }, []);

    useEffect(() => {
        if (id === null) return;
        const request = dispatch(landedCost({ id }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => fill(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, fill, id]);

    useEffect(() => {
        const request = dispatch(landedCostReceipts({}));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setReceipts(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch]);

    const draft = record === null || record.status === "draft";
    const editable = draft && canSave;

    const save = (then?: (saved: LandedCost) => void) => {
        dispatch(
            saveLandedCost({
                input: {
                    id: record?.id ?? null,
                    cost_date: costDate,
                    description,
                    purchase_invoice_id: record?.purchase_invoice_id ?? null,
                    lines,
                    receipts: chosen,
                },
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        fill(data);
                        if (then) {
                            then(data);
                        } else {
                            toast.add({
                                type: "success",
                                title: t("landed_costs.saved"),
                            });
                        }
                        if (id === null) {
                            navigate(
                                `${LANDED_COSTS_ROUTE}/reszletek/${data.id}`,
                                {
                                    replace: true,
                                },
                            );
                        }
                    },
                }),
            )
            .catch(() => undefined);
    };

    const act = (
        action: typeof validateLandedCost | typeof cancelLandedCost,
        recordId: string,
    ) => {
        dispatch(action({ id: recordId }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        dispatch(landedCost({ id: recordId }))
                            .unwrap()
                            .then((r) =>
                                handleApiResult(r, {
                                    onSuccess: ({ data }) => fill(data),
                                }),
                            )
                            .catch(() => undefined);
                    },
                }),
            )
            .catch(() => undefined);
    };

    const remove = () => {
        if (record === null) return;
        if (!window.confirm(t("landed_costs.confirm_delete"))) return;
        dispatch(deleteLandedCost({ id: record.id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => navigate(`${LANDED_COSTS_ROUTE}/lista`),
                }),
            )
            .catch(() => undefined);
    };

    const changeLine = (index: number, change: Partial<LandedCostLineInput>) =>
        setLines(lines.map((l, i) => (i === index ? { ...l, ...change } : l)));

    const shown: Receipt[] = draft ? receipts : (record?.receipts ?? []);

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-2">
                        {record?.number ?? t("landed_costs.new")}
                        {record !== null ? (
                            <Badge variant={statusVariant(record.status)}>
                                {t(`landed_costs.status.${record.status}`, {
                                    defaultValue: record.status,
                                })}
                            </Badge>
                        ) : null}
                    </CardTitle>
                    <div className="flex flex-wrap gap-2">
                        {editable ? (
                            <Button onClick={() => save()}>
                                {t("landed_costs.save")}
                            </Button>
                        ) : null}
                        {draft && canPost && canSave ? (
                            <Button
                                onClick={() =>
                                    save((saved) =>
                                        act(validateLandedCost, saved.id),
                                    )
                                }
                            >
                                {t("landed_costs.validate")}
                            </Button>
                        ) : null}
                        {record !== null && draft && canCancel ? (
                            <Button
                                variant="outline"
                                onClick={() => act(cancelLandedCost, record.id)}
                            >
                                {t("landed_costs.cancel")}
                            </Button>
                        ) : null}
                        {record !== null && draft && canDelete ? (
                            <Button variant="outline" onClick={remove}>
                                {t("landed_costs.delete")}
                            </Button>
                        ) : null}
                    </div>
                </CardHeader>
                <CardContent className="grid gap-4 md:grid-cols-2">
                    <div className="space-y-1">
                        <Label htmlFor="cost-date">
                            {t("landed_costs.date")}
                        </Label>
                        <Input
                            id="cost-date"
                            type="date"
                            value={costDate}
                            disabled={!editable}
                            onChange={(e) => setCostDate(e.target.value)}
                        />
                    </div>
                    <div className="space-y-1">
                        <Label htmlFor="description">
                            {t("landed_costs.description")}
                        </Label>
                        <Input
                            id="description"
                            value={description}
                            disabled={!editable}
                            onChange={(e) => setDescription(e.target.value)}
                        />
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>{t("landed_costs.lines_title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-2">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("landed_costs.description")}
                                </TableHead>
                                <TableHead>
                                    {t("landed_costs.split_method")}
                                </TableHead>
                                <TableHead>
                                    {t("landed_costs.account")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("landed_costs.amount")}
                                </TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {lines.map((line, index) => (
                                <TableRow key={index}>
                                    <TableCell>
                                        <Input
                                            aria-label={t(
                                                "landed_costs.description",
                                            )}
                                            value={line.description}
                                            disabled={!editable}
                                            onChange={(e) =>
                                                changeLine(index, {
                                                    description: e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell className="min-w-44">
                                        <OptionSelect
                                            id={`split-${index}`}
                                            options={enumOptions(
                                                SPLIT_METHODS,
                                                (k) =>
                                                    t(
                                                        `landed_costs.split.${k}`,
                                                    ),
                                            )}
                                            value={line.split_method}
                                            onChange={(value) =>
                                                changeLine(index, {
                                                    split_method: value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell className="min-w-56">
                                        <OptionCombobox
                                            id={`account-${index}`}
                                            options={accounts}
                                            value={line.account_id ?? ""}
                                            disabled={!editable}
                                            onChange={(value) =>
                                                changeLine(index, {
                                                    account_id:
                                                        value === ""
                                                            ? null
                                                            : value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell className="text-right">
                                        <Input
                                            aria-label={t(
                                                "landed_costs.amount",
                                            )}
                                            className="w-32 text-right"
                                            value={line.amount}
                                            disabled={!editable}
                                            onChange={(e) =>
                                                changeLine(index, {
                                                    amount: e.target.value,
                                                })
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        {editable && lines.length > 1 ? (
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() =>
                                                    setLines(
                                                        lines.filter(
                                                            (_, i) =>
                                                                i !== index,
                                                        ),
                                                    )
                                                }
                                            >
                                                {t("landed_costs.remove_line")}
                                            </Button>
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {editable ? (
                        <Button
                            variant="outline"
                            onClick={() =>
                                setLines([...lines, { ...EMPTY_LINE }])
                            }
                        >
                            {t("landed_costs.add_line")}
                        </Button>
                    ) : null}
                    <p className="text-sm text-muted-foreground">
                        {t("landed_costs.account_help")}
                    </p>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>{t("landed_costs.receipts_title")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead />
                                <TableHead>{t("landed_costs.date")}</TableHead>
                                <TableHead>
                                    {t("landed_costs.product")}
                                </TableHead>
                                <TableHead>
                                    {t("landed_costs.warehouse")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("landed_costs.quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("landed_costs.value")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {shown.map((receipt) => (
                                <TableRow key={receipt.movement_id}>
                                    <TableCell>
                                        <Checkbox
                                            aria-label={receipt.product_name}
                                            checked={chosen.includes(
                                                receipt.movement_id,
                                            )}
                                            disabled={!editable}
                                            onCheckedChange={(checked) =>
                                                setChosen(
                                                    checked === true
                                                        ? [
                                                              ...chosen,
                                                              receipt.movement_id,
                                                          ]
                                                        : chosen.filter(
                                                              (m) =>
                                                                  m !==
                                                                  receipt.movement_id,
                                                          ),
                                                )
                                            }
                                        />
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(receipt.layer_date)}
                                    </TableCell>
                                    <TableCell>
                                        {receipt.product_name}
                                    </TableCell>
                                    <TableCell>
                                        {receipt.warehouse_name ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatNumber(receipt.quantity)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatMoney(receipt.value)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            {record !== null && record.adjustments.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>
                            {t("landed_costs.adjustments_title")}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("landed_costs.cost_line")}
                                    </TableHead>
                                    <TableHead>
                                        {t("landed_costs.product")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("landed_costs.quantity")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("landed_costs.former_cost")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("landed_costs.additional_cost")}
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {record.adjustments.map((a, index) => (
                                    <TableRow key={index}>
                                        <TableCell>{a.cost_line}</TableCell>
                                        <TableCell>{a.product_name}</TableCell>
                                        <TableCell className="text-right">
                                            {formatNumber(a.quantity)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(a.former_cost)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(a.additional_cost)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}
