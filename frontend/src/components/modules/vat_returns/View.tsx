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
import { Download, Lock, Save, Trash } from "lucide-react";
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
    editableCodes,
    fieldLabel,
    GRID_SECTIONS,
    gridAmount,
    gridText,
    hasLines,
    isAbolishedGrid,
    isLayoutGrid,
    isTypedIn,
    manualField,
    type ManualField,
} from "./lib/grids";
import { manualToApi, periodLabel, saveBlob } from "./lib/helpers";
import { GridLinesDialog } from "./GridLinesDialog";
import { ReturnStatus } from "./ReturnStatus";
import { AppOn, Can } from "@/components/modules/access/Can";

type ManualForm = Record<string, string>;

type ViewData = VatReturn & { manual_fields?: ManualField[] | null };

/** The editable grids of the server's field definition, as typed. */
function manualForm(data: ViewData): ManualForm {
    const form: ManualForm = {};
    for (const code of editableCodes(data)) {
        const value = gridText(data.manual_grids, code);
        form[code] = value === "" ? "" : formatAmount(value).replace(/\s/g, "");
    }
    return form;
}

/** A VAT return with its grids as on the official form. */
export default function View() {
    const { t, i18n } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const [data, setData] = React.useState<ViewData | null>(null);
    const [form, setForm] = React.useState<ManualForm | null>(null);
    const [errors, setErrors] = React.useState<VatReturnErrors | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [busy, setBusy] = React.useState(false);
    const [grid, setGrid] = React.useState<string | null>(null);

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
    // The Belgian form has a screen of its own; a return of another pack
    // shows its grids as a list (`country` from the server).
    const belgian = (data.country ?? "BE") === "BE";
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
                    grids: Object.fromEntries(
                        editableCodes(data).map((code) => [
                            code,
                            manualToApi(form[code] ?? ""),
                        ]),
                    ),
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

    const label = (code: string) =>
        fieldLabel(manualField(data, code), i18n.language) ??
        (isLayoutGrid(code) ? t(`vat.grids.g${code}`) : "");

    const amountCell = (code: string) => {
        const field = manualField(data, code);
        if (draft && field?.editable) {
            const error = errors?.[`grid_${code}`] as string | null | undefined;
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
        // Typed in but not editable: a grid kept from an older form (an
        // abolished one also once closed).
        if (isAbolishedGrid(code) || (draft && isTypedIn(data, code)))
            return (
                <div>
                    {formatAmount(gridAmount(data, code))}
                    <p
                        className="text-xs text-muted-foreground"
                        data-testid={`grid-${code}-read-only`}
                    >
                        {isAbolishedGrid(code)
                            ? t("vat.grid_91_abolished")
                            : t("vat.manual_read_only")}
                    </p>
                </div>
            );
        return formatAmount(gridAmount(data, code));
    };

    const gridRow = (code: string) => (
        <TableRow key={code} data-testid={`grid-${code}`}>
            <TableCell className="w-16 font-mono">
                {hasLines(data, code) ? (
                    <button
                        type="button"
                        className="underline"
                        onClick={() => setGrid(code)}
                    >
                        {code}
                    </button>
                ) : (
                    code
                )}
            </TableCell>
            <TableCell>{label(code)}</TableCell>
            <TableCell className="w-48 text-right">
                {amountCell(code)}
            </TableCell>
        </TableRow>
    );

    // Another pack: its computed grids and its typed-in fields, by code.
    const otherCodes = [
        ...new Set([
            ...Object.keys(data.grids ?? {}),
            ...(data.manual_fields ?? []).map((field) => field.code),
            ...Object.keys(data.manual_grids ?? {}),
        ]),
    ].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));

    return (
        <>
            {grid ? (
                <GridLinesDialog
                    returnId={data.id}
                    grid={grid}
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
                        <AppOn app="be_intervat">
                            <Can module="vat_returns" action="file">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleDownload()}
                                >
                                    {t("vat.download_xml")} <Download />
                                </Button>
                            </Can>
                        </AppOn>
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
                                    onClick={() => setGrid("none")}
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
                    {draft ? (
                        <p className="text-sm text-muted-foreground">
                            {belgian
                                ? t("vat.manual_hint")
                                : t("vat.manual_hint_other")}
                        </p>
                    ) : null}
                    {belgian ? (
                        GRID_SECTIONS.map((section) => ({
                            ...section,
                            // An abolished grid only where a return has it.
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
                                            {section.grids.map(gridRow)}
                                        </TableBody>
                                    </Table>
                                </section>
                            ))
                    ) : (
                        <Table data-testid="grid-list">
                            <TableBody>{otherCodes.map(gridRow)}</TableBody>
                        </Table>
                    )}
                </CardContent>
            </Card>
        </>
    );
}
