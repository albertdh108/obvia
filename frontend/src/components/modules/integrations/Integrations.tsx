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
import { Badge } from "@/components/ui/badge.tsx";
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
import { Textarea } from "@/components/ui/textarea.tsx";
import { Alert, AlertDescription } from "@/components/ui/alert.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "../access/lib/use_access";
import { formatDateTime, useRunner } from "../access/lib/admin_run";
import { Problem, StatusRow, type LoadStatus } from "../access/admin/common";
import {
    type Delivery,
    type Integration,
    type Options,
    type Webhook,
    createKey,
    deleteWebhook,
    integrationOptions,
    listDeliveries,
    listIntegrations,
    listWebhooks,
    parseList,
    resendDelivery,
    revokeKey,
    saveIntegration,
    saveWebhook,
} from "./lib/service";
import { eventName, scopeLabel } from "./lib/labels";
import Mcp from "./Mcp";
import ApprovalPolicy from "@/components/modules/approvals/Policy";

const SELECT =
    "border-input bg-transparent h-9 rounded-md border px-3 text-sm shadow-xs";

interface IntegrationForm {
    id?: string;
    name: string;
    description: string;
    active: boolean;
    role_ids: string[];
}

interface KeyForm {
    integration: Integration;
    name: string;
    scopes: string[];
    expires: string;
    addresses: string;
}

interface WebhookForm {
    id?: string;
    integration_id: string;
    name: string;
    url: string;
    events: string[];
    active: boolean;
    new_secret: boolean;
}

/** A secret shown once, right after it was made. */
function Shown({
    title,
    value,
    onClose,
}: {
    title: string;
    value: string;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    return (
        <Alert className="mb-4" data-testid="shown-secret">
            <AlertDescription>
                <div className="font-medium">{title}</div>
                <code className="block break-all py-2 text-sm">{value}</code>
                <div className="flex gap-2">
                    <Button
                        size="sm"
                        variant="outline"
                        onClick={() =>
                            void navigator.clipboard
                                ?.writeText(value)
                                .then(() =>
                                    toast.add({
                                        type: "success",
                                        title: t("integrations.copied"),
                                    }),
                                )
                        }
                    >
                        {t("integrations.copy")}
                    </Button>
                    <Button size="sm" onClick={onClose}>
                        {t("integrations.stored_it")}
                    </Button>
                </div>
            </AlertDescription>
        </Alert>
    );
}

function toggle(list: string[], value: string, on: boolean): string[] {
    return on
        ? [...new Set([...list, value])]
        : list.filter((v) => v !== value);
}

/**
 * Settings > Integraties: the integrations of the company (principals for
 * other programs, with roles), their API keys and the webhooks with their
 * deliveries (decision 32: only the bedrijfsbeheerder changes them).
 */
export default function Integrations() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("integrations", "administer");
    const [integrations, setIntegrations] = useState<Integration[]>([]);
    const [options, setOptions] = useState<Options | null>(null);
    const [webhooks, setWebhooks] = useState<Webhook[]>([]);
    const [status, setStatus] = useState<LoadStatus>("loading");
    const [form, setForm] = useState<IntegrationForm | null>(null);
    const [keyForm, setKeyForm] = useState<KeyForm | null>(null);
    const [hookForm, setHookForm] = useState<WebhookForm | null>(null);
    const [shown, setShown] = useState<{ title: string; value: string } | null>(
        null,
    );
    const [deliveriesOf, setDeliveriesOf] = useState<Webhook | null>(null);
    const [deliveries, setDeliveries] = useState<Delivery[]>([]);
    const { busy, problem, run } = useRunner();

    const load = useCallback(() => {
        Promise.all([
            dispatch(listIntegrations({})).unwrap(),
            dispatch(integrationOptions({})).unwrap(),
            dispatch(listWebhooks({})).unwrap(),
        ])
            .then(([list, opts, hooks]) => {
                if (
                    list.kind === "success" &&
                    opts.kind === "success" &&
                    hooks.kind === "success"
                ) {
                    setIntegrations(list.data.data);
                    setOptions(opts.data.data);
                    setWebhooks(hooks.data.data);
                    setStatus("ready");
                } else if (
                    list.kind !== "aborted" &&
                    opts.kind !== "aborted" &&
                    hooks.kind !== "aborted"
                ) {
                    setStatus("failed");
                }
            })
            .catch(() => setStatus("failed"));
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const reloadHooks = () =>
        void dispatch(listWebhooks({}))
            .unwrap()
            .then((r) => r.kind === "success" && setWebhooks(r.data.data));

    const showDeliveries = (hook: Webhook) => {
        setDeliveriesOf(hook);
        void dispatch(listDeliveries({ id: hook.id }))
            .unwrap()
            .then((r) => r.kind === "success" && setDeliveries(r.data.data));
    };

    const submitIntegration = () => {
        if (form === null) return;
        void run(
            () =>
                dispatch(
                    saveIntegration({
                        id: form.id,
                        name: form.name,
                        description: form.description,
                        active: form.id ? form.active : undefined,
                        role_ids: form.role_ids,
                        silent: true,
                    }),
                ).unwrap(),
            (data) => {
                setIntegrations(data.data);
                setForm(null);
                toast.add({ type: "success", title: t("integrations.saved") });
            },
        );
    };

    const submitKey = () => {
        if (keyForm === null) return;
        void run(
            () =>
                dispatch(
                    createKey({
                        integration_id: keyForm.integration.id,
                        name: keyForm.name,
                        scopes: keyForm.scopes,
                        expires_at: keyForm.expires
                            ? new Date(
                                  `${keyForm.expires}T23:59:59`,
                              ).toISOString()
                            : null,
                        ip_allowlist: parseList(keyForm.addresses),
                        silent: true,
                    }),
                ).unwrap(),
            (data) => {
                setKeyForm(null);
                setShown({
                    title: t("integrations.key_shown_once"),
                    value: data.data.token,
                });
                load();
            },
        );
    };

    const revoke = (id: string) => {
        if (!window.confirm(t("integrations.revoke_confirm"))) return;
        void run(
            () => dispatch(revokeKey({ id, silent: true })).unwrap(),
            (data) => {
                setIntegrations(data.data);
                toast.add({
                    type: "success",
                    title: t("integrations.revoked"),
                });
            },
        );
    };

    const submitHook = () => {
        if (hookForm === null) return;
        void run(
            () =>
                dispatch(
                    saveWebhook({
                        id: hookForm.id,
                        integration_id: hookForm.id
                            ? undefined
                            : hookForm.integration_id,
                        name: hookForm.name,
                        url: hookForm.url,
                        events: hookForm.events,
                        active: hookForm.id ? hookForm.active : undefined,
                        new_secret: hookForm.new_secret,
                        silent: true,
                    }),
                ).unwrap(),
            (data) => {
                setHookForm(null);
                if (data.data.secret) {
                    setShown({
                        title: t("integrations.secret_shown_once"),
                        value: data.data.secret,
                    });
                }
                reloadHooks();
                toast.add({ type: "success", title: t("integrations.saved") });
            },
        );
    };

    const removeHook = (hook: Webhook) => {
        if (!window.confirm(t("integrations.delete_webhook_confirm"))) return;
        void run(
            () =>
                dispatch(deleteWebhook({ id: hook.id, silent: true })).unwrap(),
            (data) => {
                setWebhooks(data.data);
                if (deliveriesOf?.id === hook.id) setDeliveriesOf(null);
            },
        );
    };

    const resend = (delivery: Delivery) => {
        void run(
            () =>
                dispatch(
                    resendDelivery({ id: delivery.id, silent: true }),
                ).unwrap(),
            () => {
                if (deliveriesOf) showDeliveries(deliveriesOf);
                toast.add({ type: "success", title: t("integrations.resent") });
            },
        );
    };

    const integrationOf = (id: string) => integrations.find((i) => i.id === id);

    return (
        <div className="flex flex-col gap-6">
            <Card>
                <CardHeader>
                    <CardTitle>{t("integrations.title")}</CardTitle>
                    <p className="text-muted-foreground text-sm">
                        {t("integrations.intro")}
                    </p>
                    {!administers && (
                        <p
                            className="text-muted-foreground text-sm"
                            data-testid="only-admin"
                        >
                            {t("integrations.only_admin")}
                        </p>
                    )}
                </CardHeader>
                <CardContent>
                    <Problem message={problem} />
                    {shown && (
                        <Shown
                            title={shown.title}
                            value={shown.value}
                            onClose={() => setShown(null)}
                        />
                    )}
                    {administers && form === null && (
                        <Button
                            className="mb-4"
                            onClick={() =>
                                setForm({
                                    name: "",
                                    description: "",
                                    active: true,
                                    role_ids: [],
                                })
                            }
                            data-testid="new-integration"
                        >
                            {t("integrations.new")}
                        </Button>
                    )}
                    {form && (
                        <div
                            className="mb-6 flex flex-col gap-3 rounded-md border p-4"
                            data-testid="integration-form"
                        >
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="integration-name">
                                    {t("integrations.name")}
                                </Label>
                                <Input
                                    id="integration-name"
                                    value={form.name}
                                    maxLength={100}
                                    onChange={(e) =>
                                        setForm({
                                            ...form,
                                            name: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="integration-description">
                                    {t("integrations.description")}
                                </Label>
                                <Textarea
                                    id="integration-description"
                                    value={form.description}
                                    onChange={(e) =>
                                        setForm({
                                            ...form,
                                            description: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <span className="text-sm font-medium">
                                    {t("integrations.roles")}
                                </span>
                                <span className="text-muted-foreground text-xs">
                                    {t("integrations.roles_hint")}
                                </span>
                                {options?.roles.map((role) => (
                                    <label
                                        key={role.id}
                                        className="flex items-center gap-2 text-sm"
                                    >
                                        <Checkbox
                                            checked={form.role_ids.includes(
                                                role.id,
                                            )}
                                            onCheckedChange={(on) =>
                                                setForm({
                                                    ...form,
                                                    role_ids: toggle(
                                                        form.role_ids,
                                                        role.id,
                                                        on === true,
                                                    ),
                                                })
                                            }
                                            data-testid={`role-${role.key}`}
                                        />
                                        {t(`access.role_names.${role.key}`, {
                                            defaultValue: role.name,
                                        })}
                                    </label>
                                ))}
                            </div>
                            {form.id && (
                                <label className="flex items-center gap-2 text-sm">
                                    <Checkbox
                                        checked={form.active}
                                        onCheckedChange={(on) =>
                                            setForm({
                                                ...form,
                                                active: on === true,
                                            })
                                        }
                                    />
                                    {t("integrations.active")}
                                </label>
                            )}
                            <div className="flex gap-2">
                                <Button
                                    disabled={busy}
                                    onClick={submitIntegration}
                                    data-testid="save-integration"
                                >
                                    {t("integrations.save")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setForm(null)}
                                >
                                    {t("integrations.cancel")}
                                </Button>
                            </div>
                        </div>
                    )}
                    {keyForm && (
                        <div
                            className="mb-6 flex flex-col gap-3 rounded-md border p-4"
                            data-testid="key-form"
                        >
                            <div className="font-medium">
                                {t("integrations.new_key_for", {
                                    name: keyForm.integration.name,
                                })}
                            </div>
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="key-name">
                                    {t("integrations.key_name")}
                                </Label>
                                <Input
                                    id="key-name"
                                    value={keyForm.name}
                                    maxLength={100}
                                    onChange={(e) =>
                                        setKeyForm({
                                            ...keyForm,
                                            name: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <span className="text-sm font-medium">
                                    {t("integrations.scopes")}
                                </span>
                                <span className="text-muted-foreground text-xs">
                                    {t("integrations.scopes_hint")}
                                </span>
                                <div className="grid gap-1 sm:grid-cols-2">
                                    {keyForm.integration.permissions.map(
                                        (scope) => (
                                            <label
                                                key={scope}
                                                className="flex items-center gap-2 text-sm"
                                            >
                                                <Checkbox
                                                    checked={keyForm.scopes.includes(
                                                        scope,
                                                    )}
                                                    onCheckedChange={(on) =>
                                                        setKeyForm({
                                                            ...keyForm,
                                                            scopes: toggle(
                                                                keyForm.scopes,
                                                                scope,
                                                                on === true,
                                                            ),
                                                        })
                                                    }
                                                    data-testid={`scope-${scope}`}
                                                />
                                                {scopeLabel(t, scope)}
                                            </label>
                                        ),
                                    )}
                                </div>
                            </div>
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="key-expires">
                                    {t("integrations.expires")}
                                </Label>
                                <Input
                                    id="key-expires"
                                    type="date"
                                    value={keyForm.expires}
                                    onChange={(e) =>
                                        setKeyForm({
                                            ...keyForm,
                                            expires: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="key-addresses">
                                    {t("integrations.addresses")}
                                </Label>
                                <Textarea
                                    id="key-addresses"
                                    value={keyForm.addresses}
                                    placeholder="203.0.113.7, 198.51.100.0/24"
                                    onChange={(e) =>
                                        setKeyForm({
                                            ...keyForm,
                                            addresses: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex gap-2">
                                <Button
                                    disabled={busy}
                                    onClick={submitKey}
                                    data-testid="save-key"
                                >
                                    {t("integrations.create_key")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setKeyForm(null)}
                                >
                                    {t("integrations.cancel")}
                                </Button>
                            </div>
                        </div>
                    )}
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("integrations.integration")}
                                </TableHead>
                                <TableHead>{t("integrations.roles")}</TableHead>
                                <TableHead>{t("integrations.keys")}</TableHead>
                                {administers && <TableHead />}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <StatusRow
                                status={status}
                                count={integrations.length}
                                columns={administers ? 4 : 3}
                                empty={t("integrations.empty")}
                            />
                            {integrations.map((integration) => (
                                <TableRow
                                    key={integration.id}
                                    data-testid={`integration-${integration.name}`}
                                >
                                    <TableCell>
                                        <div className="font-medium">
                                            {integration.name}
                                        </div>
                                        <div className="text-muted-foreground text-sm">
                                            {integration.description}
                                        </div>
                                        {!integration.active && (
                                            <Badge variant="secondary">
                                                {t("integrations.inactive")}
                                            </Badge>
                                        )}
                                    </TableCell>
                                    <TableCell>
                                        {integration.roles
                                            .map((r) =>
                                                t(
                                                    `access.role_names.${r.key}`,
                                                    {
                                                        defaultValue: r.name,
                                                    },
                                                ),
                                            )
                                            .join(", ")}
                                    </TableCell>
                                    <TableCell>
                                        {integration.keys.length === 0 && (
                                            <span className="text-muted-foreground text-sm">
                                                {t("integrations.no_keys")}
                                            </span>
                                        )}
                                        {integration.keys.map((key) => (
                                            <div
                                                key={key.id}
                                                className="flex flex-wrap items-center gap-2 py-1 text-sm"
                                                data-testid={`key-${key.name}`}
                                            >
                                                <span className="font-medium">
                                                    {key.name}
                                                </span>
                                                <code className="text-xs">
                                                    {key.shown}
                                                </code>
                                                {key.revoked_at ? (
                                                    <Badge variant="outline">
                                                        {t(
                                                            "integrations.key_revoked",
                                                        )}
                                                    </Badge>
                                                ) : (
                                                    <>
                                                        <span className="text-muted-foreground text-xs">
                                                            {key.last_used_at
                                                                ? t(
                                                                      "integrations.last_used",
                                                                      {
                                                                          at: formatDateTime(
                                                                              key.last_used_at,
                                                                          ),
                                                                      },
                                                                  )
                                                                : t(
                                                                      "integrations.never_used",
                                                                  )}
                                                        </span>
                                                        {key.expires_at && (
                                                            <span className="text-muted-foreground text-xs">
                                                                {t(
                                                                    "integrations.expires_at",
                                                                    {
                                                                        at: formatDateTime(
                                                                            key.expires_at,
                                                                        ),
                                                                    },
                                                                )}
                                                            </span>
                                                        )}
                                                        {administers && (
                                                            <Button
                                                                size="sm"
                                                                variant="outline"
                                                                disabled={busy}
                                                                onClick={() =>
                                                                    revoke(
                                                                        key.id,
                                                                    )
                                                                }
                                                                data-testid={`revoke-${key.name}`}
                                                            >
                                                                {t(
                                                                    "integrations.revoke",
                                                                )}
                                                            </Button>
                                                        )}
                                                    </>
                                                )}
                                            </div>
                                        ))}
                                    </TableCell>
                                    {administers && (
                                        <TableCell className="text-right">
                                            <div className="flex justify-end gap-2">
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setForm({
                                                            id: integration.id,
                                                            name: integration.name,
                                                            description:
                                                                integration.description,
                                                            active: integration.active,
                                                            role_ids:
                                                                integration.roles.map(
                                                                    (r) => r.id,
                                                                ),
                                                        })
                                                    }
                                                >
                                                    {t("integrations.edit")}
                                                </Button>
                                                <Button
                                                    size="sm"
                                                    disabled={
                                                        !integration.active
                                                    }
                                                    onClick={() =>
                                                        setKeyForm({
                                                            integration,
                                                            name: "",
                                                            scopes: [],
                                                            expires: "",
                                                            addresses: "",
                                                        })
                                                    }
                                                    data-testid={`new-key-${integration.name}`}
                                                >
                                                    {t("integrations.new_key")}
                                                </Button>
                                            </div>
                                        </TableCell>
                                    )}
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            {/* Remounted when the integrations change, to list them all. */}
            <Mcp key={integrations.map((i) => `${i.id}:${i.name}`).join()} />
            {/* Left out of a build without approvals (docs/build-profiles.md). */}
            {__OBVIA_APPROVALS__ ? (
                <ApprovalPolicy
                    key={integrations.map((i) => `${i.id}:${i.name}`).join()}
                />
            ) : null}
            <Card>
                <CardHeader>
                    <CardTitle>{t("integrations.webhooks")}</CardTitle>
                    <p className="text-muted-foreground text-sm">
                        {t("integrations.webhooks_intro")}
                    </p>
                </CardHeader>
                <CardContent>
                    {administers && hookForm === null && (
                        <Button
                            className="mb-4"
                            disabled={integrations.length === 0}
                            onClick={() =>
                                setHookForm({
                                    integration_id: integrations[0]?.id ?? "",
                                    name: "",
                                    url: "https://",
                                    events: [],
                                    active: true,
                                    new_secret: false,
                                })
                            }
                            data-testid="new-webhook"
                        >
                            {t("integrations.new_webhook")}
                        </Button>
                    )}
                    {hookForm && (
                        <div
                            className="mb-6 flex flex-col gap-3 rounded-md border p-4"
                            data-testid="webhook-form"
                        >
                            {!hookForm.id && (
                                <div className="flex flex-col gap-1">
                                    <Label htmlFor="webhook-integration">
                                        {t("integrations.integration")}
                                    </Label>
                                    <select
                                        id="webhook-integration"
                                        className={SELECT}
                                        value={hookForm.integration_id}
                                        onChange={(e) =>
                                            setHookForm({
                                                ...hookForm,
                                                integration_id: e.target.value,
                                                events: [],
                                            })
                                        }
                                    >
                                        {integrations.map((i) => (
                                            <option key={i.id} value={i.id}>
                                                {i.name}
                                            </option>
                                        ))}
                                    </select>
                                </div>
                            )}
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="webhook-name">
                                    {t("integrations.name")}
                                </Label>
                                <Input
                                    id="webhook-name"
                                    value={hookForm.name}
                                    maxLength={100}
                                    onChange={(e) =>
                                        setHookForm({
                                            ...hookForm,
                                            name: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <Label htmlFor="webhook-url">
                                    {t("integrations.url")}
                                </Label>
                                <Input
                                    id="webhook-url"
                                    value={hookForm.url}
                                    onChange={(e) =>
                                        setHookForm({
                                            ...hookForm,
                                            url: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex flex-col gap-1">
                                <span className="text-sm font-medium">
                                    {t("integrations.events")}
                                </span>
                                <span className="text-muted-foreground text-xs">
                                    {t("integrations.events_hint")}
                                </span>
                                <div className="grid gap-1 sm:grid-cols-2">
                                    {options?.events.map((event) => {
                                        // An event about the integration's
                                        // own requests needs no permission.
                                        const visible =
                                            event.permission === "" ||
                                            (integrationOf(
                                                hookForm.integration_id,
                                            )?.permissions.includes(
                                                event.permission,
                                            ) ??
                                                false);
                                        return (
                                            <label
                                                key={event.name}
                                                className="flex items-center gap-2 text-sm"
                                            >
                                                <Checkbox
                                                    disabled={!visible}
                                                    checked={hookForm.events.includes(
                                                        event.name,
                                                    )}
                                                    onCheckedChange={(on) =>
                                                        setHookForm({
                                                            ...hookForm,
                                                            events: toggle(
                                                                hookForm.events,
                                                                event.name,
                                                                on === true,
                                                            ),
                                                        })
                                                    }
                                                    data-testid={`event-${event.name}`}
                                                />
                                                {eventName(t, event.name)}
                                            </label>
                                        );
                                    })}
                                </div>
                            </div>
                            {hookForm.id && (
                                <>
                                    <label className="flex items-center gap-2 text-sm">
                                        <Checkbox
                                            checked={hookForm.active}
                                            onCheckedChange={(on) =>
                                                setHookForm({
                                                    ...hookForm,
                                                    active: on === true,
                                                })
                                            }
                                        />
                                        {t("integrations.active")}
                                    </label>
                                    <label className="flex items-center gap-2 text-sm">
                                        <Checkbox
                                            checked={hookForm.new_secret}
                                            onCheckedChange={(on) =>
                                                setHookForm({
                                                    ...hookForm,
                                                    new_secret: on === true,
                                                })
                                            }
                                        />
                                        {t("integrations.new_secret")}
                                    </label>
                                </>
                            )}
                            <div className="flex gap-2">
                                <Button
                                    disabled={busy}
                                    onClick={submitHook}
                                    data-testid="save-webhook"
                                >
                                    {t("integrations.save")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setHookForm(null)}
                                >
                                    {t("integrations.cancel")}
                                </Button>
                            </div>
                        </div>
                    )}
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>
                                    {t("integrations.webhook")}
                                </TableHead>
                                <TableHead>
                                    {t("integrations.events")}
                                </TableHead>
                                <TableHead>{t("integrations.state")}</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <StatusRow
                                status={status}
                                count={webhooks.length}
                                columns={4}
                                empty={t("integrations.no_webhooks")}
                            />
                            {webhooks.map((hook) => (
                                <TableRow
                                    key={hook.id}
                                    data-testid={`webhook-${hook.name}`}
                                >
                                    <TableCell>
                                        <div className="font-medium">
                                            {hook.name}
                                        </div>
                                        <div className="text-muted-foreground text-xs break-all">
                                            {hook.url}
                                        </div>
                                        <div className="text-muted-foreground text-xs">
                                            {hook.integration_name}
                                        </div>
                                    </TableCell>
                                    <TableCell className="text-sm">
                                        {hook.events
                                            .map((e) => eventName(t, e))
                                            .join(", ")}
                                    </TableCell>
                                    <TableCell>
                                        {hook.active ? (
                                            <Badge>
                                                {t("integrations.active")}
                                            </Badge>
                                        ) : (
                                            <Badge variant="secondary">
                                                {t("integrations.inactive")}
                                            </Badge>
                                        )}
                                        <div className="text-muted-foreground text-xs">
                                            {t("integrations.pending_dead", {
                                                pending: hook.pending,
                                                dead: hook.dead,
                                            })}
                                        </div>
                                    </TableCell>
                                    <TableCell className="text-right">
                                        <div className="flex justify-end gap-2">
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() =>
                                                    showDeliveries(hook)
                                                }
                                                data-testid={`deliveries-${hook.name}`}
                                            >
                                                {t("integrations.deliveries")}
                                            </Button>
                                            {administers && (
                                                <>
                                                    <Button
                                                        size="sm"
                                                        variant="outline"
                                                        onClick={() =>
                                                            setHookForm({
                                                                id: hook.id,
                                                                integration_id:
                                                                    hook.integration_id,
                                                                name: hook.name,
                                                                url: hook.url,
                                                                events: hook.events,
                                                                active: hook.active,
                                                                new_secret: false,
                                                            })
                                                        }
                                                    >
                                                        {t("integrations.edit")}
                                                    </Button>
                                                    <Button
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={busy}
                                                        onClick={() =>
                                                            removeHook(hook)
                                                        }
                                                    >
                                                        {t(
                                                            "integrations.delete",
                                                        )}
                                                    </Button>
                                                </>
                                            )}
                                        </div>
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {deliveriesOf && (
                        <div className="mt-6" data-testid="deliveries">
                            <div className="mb-2 font-medium">
                                {t("integrations.deliveries_of", {
                                    name: deliveriesOf.name,
                                })}
                            </div>
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>
                                            {t("integrations.when")}
                                        </TableHead>
                                        <TableHead>
                                            {t("integrations.event")}
                                        </TableHead>
                                        <TableHead>
                                            {t("integrations.state")}
                                        </TableHead>
                                        <TableHead>
                                            {t("integrations.answer")}
                                        </TableHead>
                                        {administers && <TableHead />}
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {deliveries.length === 0 && (
                                        <TableRow>
                                            <TableCell
                                                colSpan={administers ? 5 : 4}
                                            >
                                                {t(
                                                    "integrations.no_deliveries",
                                                )}
                                            </TableCell>
                                        </TableRow>
                                    )}
                                    {deliveries.map((d) => (
                                        <TableRow
                                            key={d.id}
                                            data-testid="delivery-row"
                                        >
                                            <TableCell>
                                                {formatDateTime(d.created_at)}
                                            </TableCell>
                                            <TableCell>
                                                {eventName(t, d.event_type)}
                                            </TableCell>
                                            <TableCell>
                                                <Badge
                                                    variant={
                                                        d.status === "delivered"
                                                            ? "default"
                                                            : d.status ===
                                                                "dead"
                                                              ? "destructive"
                                                              : "secondary"
                                                    }
                                                >
                                                    {t(
                                                        `integrations.delivery_status.${d.status}`,
                                                        {
                                                            defaultValue:
                                                                d.status,
                                                        },
                                                    )}
                                                </Badge>
                                                <div className="text-muted-foreground text-xs">
                                                    {t(
                                                        "integrations.attempts",
                                                        {
                                                            count: d.attempts,
                                                        },
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell className="text-xs break-all">
                                                {d.response_status ?? ""}{" "}
                                                {d.last_error ?? ""}
                                            </TableCell>
                                            {administers && (
                                                <TableCell className="text-right">
                                                    {d.status !== "pending" && (
                                                        <Button
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                resend(d)
                                                            }
                                                            data-testid="resend"
                                                        >
                                                            {t(
                                                                "integrations.resend",
                                                            )}
                                                        </Button>
                                                    )}
                                                </TableCell>
                                            )}
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
