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
import { Link, useNavigate, useParams } from "react-router";
import { Download, FileText, Lock, Save, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { ButtonGroup } from "@/components/ui/button-group";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import type { VatReturn, VatReturnErrors } from "./lib/schemas";
import { close, download, get, remove, update } from "./lib/slice";
import { xmlPath } from "./lib/service";
import { VAT_RETURN_ROUTE } from "./lib/route";
import {
    GRID_SECTIONS,
    type GridCode,
    gridAmount,
    gridText,
    hasLines,
    isAbolishedGrid,
    isManualGrid,
    MANUAL_GRIDS,
} from "./lib/grids";
import { manualToApi, periodLabel, saveBlob } from "./lib/helpers";
import { GridLinesDialog } from "./GridLinesDialog";
import { FormView } from "./FormView";
import { ReturnStatus } from "./ReturnStatus";
import { Can } from "@/components/modules/access/Can";

type ManualForm = Record<string, string>;

function manualForm(data: VatReturn): ManualForm {
    const form: ManualForm = {};
    const codes = data.layout?.length
        ? (data.manual_codes ?? [])
        : MANUAL_GRIDS;
    for (const code of codes) {
        const value = gridText(data.manual_grids, code);
        form[code] = value === "" ? "" : formatAmount(value).replace(/\s/g, "");
    }
    return form;
}

/** A VAT return with its grids as on the official form. */
export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const [data, setData] = React.useState<VatReturn | null>(null);
    const [form, setForm] = React.useState<ManualForm | null>(null);
    const [errors, setErrors] = React.useState<VatReturnErrors | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [busy, setBusy] = React.useState(false);
    const [grid, setGrid] = React.useState<{
        code: GridCode | "none" | (string & {});
        label?: string;
    } | null>(null);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(get({ uuid: id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setData(data);
                setForm(manualForm(data));
            },
        });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null || form === null) return null;
    const draft = data.status === "draft";
    // A form with a layout (the Netherlands): its own lines, no XML file.
    const withLayout = (data.layout ?? []).length > 0;
    const withFile = data.filing !== "none";
    const withoutGrids = data.entries_without_grids ?? 0;
    const difference =
        data.balance_difference != null && Number(data.balance_difference) !== 0
            ? {
                  difference: formatAmount(String(data.balance_difference)),
                  ledger: formatAmount(String(data.ledger_balance ?? "")),
                  return: formatAmount(String(data.return_balance ?? "")),
              }
            : null;

    const handleSave = async () => {
        setBusy(true);
        setErrors(null);
        const result = await dispatch(
            update({
                input: {
                    id: data.id,
                    updated_at: data.updated_at ?? "",
                    grid_61: withLayout ? "" : manualToApi(form["61"] ?? ""),
                    grid_62: withLayout ? "" : manualToApi(form["62"] ?? ""),
                    ...(withLayout
                        ? {
                              grids: Object.fromEntries(
                                  Object.entries(form).map(([code, value]) => [
                                      code,
                                      manualToApi(value),
                                  ]),
                              ),
                          }
                        : {}),
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("vat.saved") });
                void load();
            },
            onFieldErrors: setErrors,
        });
    };

    const handleClose = async () => {
        setConfirm(false);
        setBusy(true);
        const result = await dispatch(
            close({ id: data.id, updated_at: data.updated_at ?? "" }),
        ).unwrap();
        setBusy(false);
        if (result.kind === "success")
            toast.add({ type: "success", title: t("vat.closed") });
        // Errors (409 changed, 422 earlier period open or locked) are shown by the thunk.
        if (result.kind !== "aborted") void load();
    };

    const handleDelete = async () => {
        const result = await dispatch(remove({ uuid: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("vat.deleted") });
                navigate(`${VAT_RETURN_ROUTE}/lista`);
            },
        });
    };

    const handleDownload = async () => {
        const result = await dispatch(
            download({ path: xmlPath.vatReturn(data.id) }),
        ).unwrap();
        if (result.kind === "success")
            saveBlob(result.data, `intervat-${data.period_start}.xml`);
    };

    const handlePdf = async () => {
        const result = await dispatch(
            download({ path: xmlPath.vatReturnPdf(data.id) }),
        ).unwrap();
        if (result.kind === "success")
            saveBlob(result.data, `btw-aangifte-${data.period_start}.pdf`);
    };

    const info: [string, React.ReactNode][] = [
        [t("vat.period"), periodLabel(data.period_start, data.period_end)],
        [t("common.status"), <ReturnStatus status={data.status} />],
    ];
    if (data.closed_at)
        info.push([t("vat.closed_at"), formatDate(data.closed_at)]);
    if (data.settlement_entry_id)
        info.push([
            t("vat.settlement_entry"),
            <Link
                className="underline font-mono"
                to={`/konyveles/reszletek/${data.settlement_entry_id}`}
            >
                {data.settlement_entry_display_number ?? t("common.details")}
            </Link>,
        ]);

    const amountCell = (code: GridCode) => {
        if (draft && isManualGrid(code)) {
            const error = errors?.[`grid_${code}`];
            return (
                <div className="ml-auto w-40">
                    <Input
                        id={`grid_${code}`}
                        aria-label={`${t("vat.grid")} ${code}`}
                        className="text-right"
                        inputMode="decimal"
                        value={form[code] ?? ""}
                        aria-invalid={!!error}
                        onChange={(e) =>
                            setForm({ ...form, [code]: e.target.value })
                        }
                    />
                    <FieldErrorV2 error={error ?? undefined} />
                </div>
            );
        }
        if (isAbolishedGrid(code))
            return (
                <div>
                    {formatAmount(gridAmount(data, code))}
                    <p
                        className="text-xs text-muted-foreground"
                        data-testid={`grid-${code}-abolished`}
                    >
                        {t("vat.grid_91_abolished")}
                    </p>
                </div>
            );
        return formatAmount(gridAmount(data, code));
    };

    return (
        <>
            {grid ? (
                <GridLinesDialog
                    returnId={data.id}
                    grid={grid.code}
                    label={grid.label}
                    onClose={() => setGrid(null)}
                />
            ) : null}
            <AlertDialog open={confirm}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("vat.close_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("vat.close_confirm_text", {
                                date: formatDate(data.period_end),
                            })}
                        </AlertDialogDescription>
                        {difference ? (
                            <AlertDialogDescription data-testid="close-difference">
                                {t("vat.close_confirm_difference", difference)}
                            </AlertDialogDescription>
                        ) : null}
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handleClose}>
                            {t("vat.close")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>{t("breadcrumb.vat_return.view")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    <ButtonGroup orientation="responsive" className="ml-auto">
                        {withFile ? (
                            <Can module="vat_returns" action="file">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleDownload()}
                                >
                                    {t("vat.download_xml")} <Download />
                                </Button>
                            </Can>
                        ) : null}
                        {withLayout ? (
                            <Button
                                variant="outline"
                                onClick={() => void handlePdf()}
                            >
                                {t("vat.download_pdf")} <FileText />
                            </Button>
                        ) : null}
                        {draft ? (
                            <>
                                <Can module="vat_returns" action="update">
                                    <Button
                                        variant="outline"
                                        disabled={busy}
                                        onClick={() => void handleSave()}
                                    >
                                        {t("vat.save_manual")} <Save />
                                    </Button>
                                </Can>
                                <Can module="vat_returns" action="close">
                                    <Button
                                        variant="outline"
                                        style={{ color: "green" }}
                                        disabled={busy}
                                        onClick={() => setConfirm(true)}
                                    >
                                        {t("vat.close")} <Lock color="green" />
                                    </Button>
                                </Can>
                                <Can module="vat_returns" action="delete">
                                    <Button
                                        variant="outline"
                                        disabled={busy}
                                        onClick={() => void handleDelete()}
                                    >
                                        {t("common.delete")} <Trash />
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                    </ButtonGroup>
                    {draft && withoutGrids > 0 ? (
                        <Alert
                            variant="destructive"
                            data-testid="without-grids"
                        >
                            <AlertDescription>
                                {t("vat.without_grids_warning", {
                                    number: withoutGrids,
                                })}{" "}
                                <button
                                    type="button"
                                    className="underline"
                                    onClick={() => setGrid({ code: "none" })}
                                >
                                    {t("vat.without_grids_show")}
                                </button>
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    {difference ? (
                        <Alert data-testid="balance-difference">
                            <AlertDescription>
                                {t(
                                    "vat.balance_difference_warning",
                                    difference,
                                )}
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    <Table>
                        <TableBody>
                            {info.map(([label, value]) => (
                                <TableRow key={label}>
                                    <TableCell className="w-56">
                                        {label}
                                    </TableCell>
                                    <TableCell>{value}</TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {draft && !withLayout ? (
                        <p className="text-sm text-muted-foreground">
                            {t("vat.manual_hint")}
                        </p>
                    ) : null}
                    {withLayout ? (
                        <FormView
                            data={data}
                            manual={form}
                            onManual={(code, value) =>
                                setForm({ ...form, [code]: value })
                            }
                            errors={errors}
                            onLines={(code, label) => setGrid({ code, label })}
                        />
                    ) : null}
                    {(withLayout ? [] : GRID_SECTIONS)
                        .map((section) => ({
                            ...section,
                            // An abolished grid only where an older return has it.
                            grids: section.grids.filter(
                                (code) =>
                                    !isAbolishedGrid(code) ||
                                    gridAmount(data, code) !== "",
                            ),
                        }))
                        .filter((section) => section.grids.length > 0)
                        .map((section) => (
                            <section
                                key={section.key}
                                data-testid="grid-section"
                            >
                                <h3 className="mb-2 font-semibold">
                                    {t(`vat.sections.${section.key}`)}
                                </h3>
                                <Table>
                                    <TableBody>
                                        {section.grids.map((code) => (
                                            <TableRow
                                                key={code}
                                                data-testid={`grid-${code}`}
                                            >
                                                <TableCell className="w-16 font-mono">
                                                    {hasLines(code) ? (
                                                        <button
                                                            type="button"
                                                            className="underline"
                                                            onClick={() =>
                                                                setGrid({
                                                                    code,
                                                                })
                                                            }
                                                        >
                                                            {code}
                                                        </button>
                                                    ) : (
                                                        code
                                                    )}
                                                </TableCell>
                                                <TableCell>
                                                    {t(`vat.grids.g${code}`)}
                                                </TableCell>
                                                <TableCell className="w-48 text-right">
                                                    {amountCell(code)}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </section>
                        ))}
                </CardContent>
            </Card>
        </>
    );
}
