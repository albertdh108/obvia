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

import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Link, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Textarea } from "@/components/ui/textarea";
import { toast } from "@/components/ui/toast-lib";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "../access/lib/use_access";
import { formatDateTime, useRunner } from "../access/lib/admin_run";
import { Problem } from "../access/admin/common";
import { type Approval, type Decision, decide, getApproval } from "./lib/api";
import {
    APPROVALS_ROUTE,
    canDecide,
    operationName,
    reasonKey,
    statusKey,
    statusVariant,
    summaryLines,
} from "./lib/helpers";
import { OperationLabel, SummaryValue } from "./Labels";

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <>
            <dt className="text-muted-foreground">{label}</dt>
            <dd>{children}</dd>
        </>
    );
}

/**
 * One request (docs/approvals.md): what will run (the summary and the body
 * exactly as received), who asked and why it waits; approve or reject it
 * with a note. Approving runs it at once with the integration's current
 * rights; the server refuses the integration itself, a person without the
 * operation's permission and a request no longer pending.
 */
export default function ApprovalView() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const id = useParams()["id"] ?? "";
    const approves = useCan("approvals", "approve");
    const [approval, setApproval] = useState<Approval | null>(null);
    const [missing, setMissing] = useState(false);
    const [note, setNote] = useState("");
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        const request = dispatch(getApproval({ uuid: id }));
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setApproval(result.data.data);
                else if (result.kind !== "aborted") setMissing(true);
            })
            .catch(() => setMissing(true));
        return () => request.abort();
    }, [dispatch, id]);

    useEffect(() => load(), [load]);

    const send = (decision: Decision) => {
        if (approval === null) return;
        if (
            decision === "approve" &&
            !window.confirm(t("approvals.confirm_approve"))
        )
            return;
        void run(
            () =>
                dispatch(
                    decide({ decision, id: approval.id, note, silent: true }),
                ).unwrap(),
            (data) => {
                setApproval(data.data);
                toast.add({
                    type: "success",
                    title:
                        decision === "approve"
                            ? t("approvals.approved", {
                                  status: t(statusKey(data.data.status)),
                              })
                            : t("approvals.rejected_done"),
                });
            },
        );
    };

    const back = (
        <Link className="text-sm underline" to={`${APPROVALS_ROUTE}/lista`}>
            {t("approvals.back")}
        </Link>
    );
    if (approval === null) {
        return (
            <Card>
                <CardContent className="flex flex-col gap-4 pt-6">
                    <p>
                        {missing
                            ? t("approvals.not_found")
                            : t("access.loading")}
                    </p>
                    {back}
                </CardContent>
            </Card>
        );
    }
    const open = canDecide(approval, new Date());
    const lines = summaryLines(approval.summary);
    return (
        <Card data-testid="approval-view">
            <CardHeader>
                <CardTitle className="flex items-center gap-3">
                    <OperationLabel name={operationName(approval.operation)} />
                    <Badge
                        variant={statusVariant(approval.status)}
                        data-testid="approval-status"
                    >
                        {t(statusKey(approval.status))}
                    </Badge>
                </CardTitle>
                {back}
            </CardHeader>
            <CardContent className="flex flex-col gap-6">
                <Problem message={problem} />
                <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-1 text-sm">
                    <Fact label={t("approvals.integration")}>
                        {approval.integration_name}
                    </Fact>
                    <Fact label={t("approvals.operation")}>
                        <span className="font-mono">{approval.operation}</span>
                    </Fact>
                    <Fact label={t("approvals.reason_label")}>
                        {t(reasonKey(approval.reason))}
                    </Fact>
                    <Fact label={t("approvals.channel")}>
                        {approval.channel === "mcp"
                            ? t("approvals.channel_mcp")
                            : t("approvals.channel_api")}
                    </Fact>
                    <Fact label={t("approvals.requested_at")}>
                        {formatDateTime(approval.requested_at)}
                    </Fact>
                    <Fact label={t("approvals.expires_at")}>
                        {formatDateTime(approval.expires_at)}
                    </Fact>
                    {approval.idempotency_key ? (
                        <Fact label={t("approvals.idempotency_key")}>
                            <span className="font-mono">
                                {approval.idempotency_key}
                            </span>
                        </Fact>
                    ) : null}
                    {lines.map((line) => (
                        <Fact
                            key={line.field}
                            label={t(`approvals.summary.${line.field}`)}
                        >
                            <SummaryValue line={line} />
                        </Fact>
                    ))}
                    {approval.decided_at ? (
                        <>
                            <Fact label={t("approvals.decided_by")}>
                                {approval.decided_by_name ?? ""}
                            </Fact>
                            <Fact label={t("approvals.decided_at")}>
                                {formatDateTime(approval.decided_at)}
                            </Fact>
                        </>
                    ) : null}
                    {approval.decision_note ? (
                        <Fact label={t("approvals.note")}>
                            {approval.decision_note}
                        </Fact>
                    ) : null}
                </dl>

                <div className="flex flex-col gap-2">
                    <div className="text-sm font-medium">
                        {t("approvals.raw_body")}
                    </div>
                    <p className="text-muted-foreground text-sm">
                        {t("approvals.raw_hint")}
                    </p>
                    <pre
                        className="bg-muted overflow-x-auto rounded-md p-3 text-xs break-all whitespace-pre-wrap"
                        data-testid="approval-body"
                    >
                        {approval.body}
                    </pre>
                    <p className="text-muted-foreground font-mono text-xs">
                        {t("approvals.hash")}: {approval.body_sha256}
                    </p>
                </div>

                {approval.result_status !== null &&
                approval.result_status !== undefined ? (
                    <div className="flex flex-col gap-2">
                        <div className="text-sm font-medium">
                            {t("approvals.result")} (
                            {t("approvals.result_status")}{" "}
                            {approval.result_status})
                        </div>
                        <pre
                            className="bg-muted overflow-x-auto rounded-md p-3 text-xs"
                            data-testid="approval-result"
                        >
                            {JSON.stringify(
                                approval.result_body ?? null,
                                null,
                                2,
                            )}
                        </pre>
                    </div>
                ) : null}

                {open && approves ? (
                    <div className="flex flex-col gap-3">
                        <p className="text-muted-foreground text-sm">
                            {t("approvals.runs_as")}
                        </p>
                        <Label className="flex flex-col items-start gap-2">
                            {t("approvals.note")}
                            <Textarea
                                value={note}
                                maxLength={1000}
                                placeholder={t("approvals.note_placeholder")}
                                onChange={(event) =>
                                    setNote(event.target.value)
                                }
                                data-testid="approval-note"
                            />
                        </Label>
                        <div className="flex gap-2">
                            <Button
                                disabled={busy}
                                onClick={() => send("approve")}
                                data-testid="approval-approve"
                            >
                                {t("approvals.approve")}
                            </Button>
                            <Button
                                variant="outline"
                                disabled={busy}
                                onClick={() => send("reject")}
                                data-testid="approval-reject"
                            >
                                {t("approvals.reject")}
                            </Button>
                        </div>
                    </div>
                ) : null}
            </CardContent>
        </Card>
    );
}
