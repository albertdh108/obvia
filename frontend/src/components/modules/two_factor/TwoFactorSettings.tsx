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

import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import { Field, FieldLabel } from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { useAppDispatch } from "@/store/hooks.ts";
import { useRunner } from "@/components/modules/access/lib/admin_run";
import { refreshAccess } from "@/components/modules/access/lib/use_access";
import { Problem } from "@/components/modules/access/admin/common";
import type { TwoFactorStatus } from "./lib/service";
import {
    twoFactorDisable,
    twoFactorRenewCodes,
    twoFactorStatus,
} from "./lib/slice";
import { CodeInput } from "./CodeInput";
import { RecoveryCodes } from "./RecoveryCodes";
import { TwoFactorSetup } from "./TwoFactorSetup";

type Asking = "renew" | "disable" | null;

/** The user's second factor in the settings: on or off, new codes, off. */
export default function TwoFactorSettings() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const { busy, problem, setProblem, run } = useRunner();
    const [status, setStatus] = useState<TwoFactorStatus | null>(null);
    const [settingUp, setSettingUp] = useState(false);
    const [asking, setAsking] = useState<Asking>(null);
    const [code, setCode] = useState("");
    const [codes, setCodes] = useState<string[] | null>(null);

    const load = useCallback(() => {
        dispatch(twoFactorStatus({}))
            .unwrap()
            .then((result) => {
                if (result.kind === "success") setStatus(result.data.data);
            })
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        load();
    }, [load]);

    const ask = (what: Asking) => {
        setProblem(null);
        setCode("");
        setAsking(what);
    };

    const submit = (e: React.SubmitEvent) => {
        e.preventDefault();
        if (asking === "renew") {
            void run(
                () =>
                    dispatch(
                        twoFactorRenewCodes({ code, silent: true }),
                    ).unwrap(),
                (data) => {
                    setCodes(data.data.recovery_codes);
                    setAsking(null);
                },
            ).then((ok) => ok || setCode(""));
        } else if (asking === "disable") {
            void run(
                () =>
                    dispatch(twoFactorDisable({ code, silent: true })).unwrap(),
                () => {
                    toast.add({
                        type: "success",
                        title: t("two_factor.disabled"),
                    });
                    setAsking(null);
                    load();
                    refreshAccess(true);
                },
            ).then((ok) => ok || setCode(""));
        }
    };

    if (status === null) return <div>{t("common.loading")}</div>;
    if (codes !== null) {
        return (
            <RecoveryCodes
                codes={codes}
                doneLabel={t("two_factor.done")}
                onDone={() => {
                    setCodes(null);
                    load();
                }}
            />
        );
    }
    if (settingUp) {
        return (
            <TwoFactorSetup
                doneLabel={t("two_factor.done")}
                onDone={() => {
                    setSettingUp(false);
                    load();
                    refreshAccess(true);
                }}
            />
        );
    }
    if (!status.on) {
        return (
            <div className="space-y-4" data-testid="two-factor-off">
                <p className="text-sm">{t("two_factor.off")}</p>
                <Button variant="outline" onClick={() => setSettingUp(true)}>
                    {t("settings.enable_two_factor")}
                </Button>
            </div>
        );
    }
    return (
        <div className="space-y-4" data-testid="two-factor-on">
            <p className="text-sm">{t("two_factor.on")}</p>
            <p className="text-sm">
                {t("two_factor.codes_left", {
                    count: status.recovery_codes_left,
                })}
            </p>
            {status.required && (
                <p className="text-sm">{t("two_factor.required_note")}</p>
            )}
            {asking === null ? (
                <div className="flex flex-wrap gap-2">
                    <Button variant="outline" onClick={() => ask("renew")}>
                        {t("two_factor.new_codes")}
                    </Button>
                    {!status.required && (
                        <Button
                            variant="outline"
                            onClick={() => ask("disable")}
                        >
                            {t("settings.disable_two_factor")}
                        </Button>
                    )}
                </div>
            ) : (
                <form
                    className="space-y-4"
                    onSubmit={submit}
                    autoComplete="off"
                >
                    <Problem message={problem} />
                    <p className="text-sm">
                        {asking === "renew"
                            ? t("two_factor.new_codes_text")
                            : t("two_factor.disable_text")}
                    </p>
                    <Field className="w-fit">
                        <FieldLabel htmlFor="two-factor-confirm">
                            {t("settings.confirmation_code")}
                        </FieldLabel>
                        <CodeInput
                            id="two-factor-confirm"
                            value={code}
                            onChange={setCode}
                            invalid={problem !== null}
                        />
                    </Field>
                    <div className="flex gap-2">
                        <Button
                            variant="outline"
                            type="button"
                            disabled={busy}
                            onClick={() => ask(null)}
                        >
                            {t("common.cancel")}
                        </Button>
                        <Button
                            type="submit"
                            disabled={busy || code.length !== 6}
                        >
                            {t("common.confirm")}
                        </Button>
                    </div>
                </form>
            )}
        </div>
    );
}
