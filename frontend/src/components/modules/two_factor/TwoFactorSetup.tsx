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

import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { QRCodeSVG } from "qrcode.react";
import { Button, Input } from "@/components/ui";
import { Field, FieldLabel } from "@/components/ui/field";
import { useAppDispatch } from "@/store/hooks.ts";
import { useRunner } from "@/components/modules/access/lib/admin_run";
import { Problem } from "@/components/modules/access/admin/common";
import type { TwoFactorSetup as Secret } from "./lib/service";
import { twoFactorConfirm, twoFactorStart } from "./lib/slice";
import { groupedKey } from "./lib/codes";
import { CodeInput } from "./CodeInput";
import { RecoveryCodes } from "./RecoveryCodes";

/**
 * Setting the second factor up: the password first (asked once, sent with
 * the setup and its confirmation), then a new secret as a QR code and as a
 * key to type, confirmed with a code of the app; then the recovery codes,
 * once.
 */
export function TwoFactorSetup({
    doneLabel,
    onDone,
}: {
    doneLabel: string;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const { busy, problem, run } = useRunner();
    const [password, setPassword] = useState("");
    const [secret, setSecret] = useState<Secret | null>(null);
    const [code, setCode] = useState("");
    const [codes, setCodes] = useState<string[] | null>(null);

    const start = (e: React.SubmitEvent) => {
        e.preventDefault();
        void run(
            () => dispatch(twoFactorStart({ password, silent: true })).unwrap(),
            (data) => {
                setSecret(data.data);
                setCode("");
            },
        );
    };

    const confirm = (e: React.SubmitEvent) => {
        e.preventDefault();
        void run(
            () =>
                dispatch(
                    twoFactorConfirm({ code, password, silent: true }),
                ).unwrap(),
            (data) => {
                setCodes(data.data.recovery_codes);
                setSecret(null);
                setPassword("");
            },
        ).then((ok) => {
            if (!ok) setCode("");
        });
    };

    if (codes !== null) {
        return (
            <RecoveryCodes
                codes={codes}
                doneLabel={doneLabel}
                onDone={onDone}
            />
        );
    }
    if (secret === null) {
        return (
            <form className="space-y-4" onSubmit={start}>
                <Problem message={problem} />
                <Field>
                    <FieldLabel htmlFor="two-factor-password">
                        {t("two_factor.password")}
                    </FieldLabel>
                    <Input
                        id="two-factor-password"
                        type="password"
                        autoComplete="current-password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                    />
                </Field>
                <Button type="submit" disabled={busy || password === ""}>
                    {t("two_factor.start")}
                </Button>
            </form>
        );
    }
    return (
        <form
            className="space-y-4"
            onSubmit={confirm}
            autoComplete="off"
            data-testid="two-factor-setup"
        >
            <Problem message={problem} />
            <p className="text-sm">{t("two_factor.step_scan")}</p>
            <div className="w-fit mx-auto bg-white p-2">
                <QRCodeSVG value={secret.uri} level="M" />
            </div>
            <p className="text-sm">{t("two_factor.manual_key")}</p>
            <p
                className="font-mono text-sm break-all select-all text-center"
                data-testid="setup-key"
            >
                {groupedKey(secret.secret)}
            </p>
            <Field className="w-fit mx-auto">
                <FieldLabel htmlFor="two-factor-code">
                    {t("two_factor.step_code")}
                </FieldLabel>
                <CodeInput
                    id="two-factor-code"
                    value={code}
                    onChange={setCode}
                    invalid={problem !== null}
                />
            </Field>
            <Button type="submit" disabled={busy || code.length !== 6}>
                {t("two_factor.confirm")}
            </Button>
        </form>
    );
}
