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

import { useCallback, useEffect, useState } from "react";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { moduleActive, useAccess, useCan } from "../access/lib/use_access";
import { useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import { type Policy, getPolicy, savePolicy } from "./lib/api";
import { operationName } from "./lib/helpers";
import { policyInput } from "./lib/policy";
import { OperationLabel } from "./Labels";

/**
 * Settings > Integraties > Goedkeuring (docs/approvals.md): which writes
 * of an integration's key wait for a person, above which amount, after
 * how many days a request expires, and per integration "always". Only
 * while the app is active; only the bedrijfsbeheerder changes it
 * (integrations:administer, decision 37 proposed).
 */
export default function ApprovalPolicy() {
    const access = useAccess();
    if (!moduleActive(access, "approvals")) return null;
    return <PolicyCard />;
}

function PolicyCard() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("integrations", "administer");
    const [policy, setPolicy] = useState<Policy | null>(null);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        const request = dispatch(getPolicy({ silent: true }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setPolicy(result.data.data);
                    setStatus("ready");
                } else if (result.kind !== "aborted") {
                    setStatus("failed");
                }
            })
            .catch(() => setStatus("failed"));
        return () => request.abort();
    }, [dispatch]);

    useEffect(() => load(), [load]);

    const change = (next: (current: Policy) => Policy) =>
        setPolicy((current) => (current === null ? current : next(current)));

    const save = () => {
        if (policy === null) return;
        void run(
            () =>
                dispatch(
                    savePolicy({ input: policyInput(policy), silent: true }),
                ).unwrap(),
            (data) => {
                setPolicy(data.data);
                toast.add({
                    type: "success",
                    title: t("approvals.policy.saved"),
                });
            },
        );
    };

    const disabled = !administers || busy;
    return (
        <Card data-testid="approval-policy">
            <CardHeader>
                <CardTitle>{t("approvals.policy.title")}</CardTitle>
                <p className="text-muted-foreground text-sm">
                    {t("approvals.policy.intro")}
                </p>
            </CardHeader>
            <CardContent className="flex flex-col gap-4">
                <Problem message={problem} />
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("approvals.operation")}</TableHead>
                            <TableHead>
                                {t("approvals.policy.required")}
                            </TableHead>
                            <TableHead>
                                {t("approvals.policy.min_amount")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <StatusRow
                            status={status}
                            count={policy?.operations.length ?? 0}
                            columns={3}
                            empty=""
                        />
                        {status === "ready" &&
                            policy?.operations.map((row) => (
                                <TableRow
                                    key={row.operation}
                                    data-testid={`policy-${operationName(row.operation)}`}
                                >
                                    <TableCell>
                                        <OperationLabel
                                            name={operationName(row.operation)}
                                        />
                                        {row.default_required ? (
                                            <span className="text-muted-foreground ml-2 text-xs">
                                                (
                                                {t(
                                                    "approvals.policy.default_on",
                                                )}
                                                )
                                            </span>
                                        ) : null}
                                    </TableCell>
                                    <TableCell>
                                        <Checkbox
                                            checked={row.required}
                                            disabled={disabled}
                                            aria-label={t(
                                                "approvals.policy.required",
                                            )}
                                            onCheckedChange={(on) =>
                                                change((p) => ({
                                                    ...p,
                                                    operations:
                                                        p.operations.map((o) =>
                                                            o.operation ===
                                                            row.operation
                                                                ? {
                                                                      ...o,
                                                                      required:
                                                                          on ===
                                                                          true,
                                                                  }
                                                                : o,
                                                        ),
                                                }))
                                            }
                                            data-testid={`policy-required-${operationName(row.operation)}`}
                                        />
                                    </TableCell>
                                    <TableCell>
                                        {row.has_amount ? (
                                            <Input
                                                className="w-32"
                                                inputMode="decimal"
                                                value={row.min_amount ?? ""}
                                                disabled={
                                                    disabled || !row.required
                                                }
                                                aria-label={t(
                                                    "approvals.policy.min_amount",
                                                )}
                                                onChange={(event) =>
                                                    change((p) => ({
                                                        ...p,
                                                        operations:
                                                            p.operations.map(
                                                                (o) =>
                                                                    o.operation ===
                                                                    row.operation
                                                                        ? {
                                                                              ...o,
                                                                              min_amount:
                                                                                  event
                                                                                      .target
                                                                                      .value,
                                                                          }
                                                                        : o,
                                                            ),
                                                    }))
                                                }
                                                data-testid={`policy-amount-${operationName(row.operation)}`}
                                            />
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                    </TableBody>
                </Table>
                <p className="text-muted-foreground text-sm">
                    {t("approvals.policy.min_amount_hint")}
                </p>

                {policy !== null && policy.integrations.length > 0 ? (
                    <div className="flex flex-col gap-2">
                        <div className="text-sm font-medium">
                            {t("approvals.policy.integrations")}
                        </div>
                        {policy.integrations.map((row) => (
                            <Label
                                key={row.integration_id}
                                className="flex items-center gap-2"
                            >
                                <Checkbox
                                    checked={row.mode === "always"}
                                    disabled={disabled}
                                    onCheckedChange={(on) =>
                                        change((p) => ({
                                            ...p,
                                            integrations: p.integrations.map(
                                                (i) =>
                                                    i.integration_id ===
                                                    row.integration_id
                                                        ? {
                                                              ...i,
                                                              mode:
                                                                  on === true
                                                                      ? "always"
                                                                      : "company",
                                                          }
                                                        : i,
                                            ),
                                        }))
                                    }
                                    data-testid={`policy-always-${row.integration_name}`}
                                />
                                {row.integration_name}
                                {row.active
                                    ? ""
                                    : ` (${t("approvals.policy.inactive")})`}
                                : {t("approvals.policy.mode_always")}
                            </Label>
                        ))}
                    </div>
                ) : null}

                {policy !== null ? (
                    <div className="flex flex-col gap-2">
                        <Label className="flex items-center gap-2">
                            {t("approvals.policy.expiry_days")}
                            <Input
                                className="w-20"
                                type="number"
                                min={1}
                                max={30}
                                value={policy.expiry_days}
                                disabled={disabled}
                                onChange={(event) =>
                                    change((p) => ({
                                        ...p,
                                        expiry_days: Number(event.target.value),
                                    }))
                                }
                                data-testid="policy-expiry"
                            />
                        </Label>
                        <p className="text-muted-foreground text-sm">
                            {t("approvals.policy.expiry_hint")}
                        </p>
                    </div>
                ) : null}
                {administers && policy !== null ? (
                    <div>
                        <Button
                            disabled={busy}
                            onClick={save}
                            data-testid="policy-save"
                        >
                            {t("approvals.policy.save")}
                        </Button>
                    </div>
                ) : null}
            </CardContent>
        </Card>
    );
}
