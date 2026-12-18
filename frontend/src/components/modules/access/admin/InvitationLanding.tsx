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

import React, { useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { useAuth } from "@/hooks/use_auth";
import type { RootState } from "@/store";
import { useAppDispatch, useAppSelector } from "@/store/hooks.ts";
import {
    type FieldErrors,
    type InvitationPreview,
    previewInvitation,
    registerInvited,
} from "../lib/admin_service";
import { INVITATION_PATH, invitationToken } from "../lib/admin";
import { acceptInvitation } from "../lib/admin_slice";
import { formatDateTime, useRunner } from "../lib/admin_run";
import { Problem } from "./common";

function stateToken(state: unknown): string {
    const token =
        typeof state === "object" && state !== null
            ? (state as { token?: unknown }).token
            : undefined;
    return typeof token === "string" ? token : "";
}

type State =
    | { kind: "loading" }
    | { kind: "invalid" }
    | { kind: "ready"; preview: InvitationPreview }
    | { kind: "accepted" }
    | { kind: "registered" };

const EMPTY = {
    first_name: "",
    last_name: "",
    password: "",
    password_confirm: "",
};

/**
 * The page of the invitation link: what the invitation is, then accept it
 * (logged in with the invited address), register (a new account) or log in
 * first (an existing account; the login comes back here).
 */
export default function InvitationLanding() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const location = useLocation();
    const { isLoggedIn, logout } = useAuth();
    const user = useAppSelector((state: RootState) => state.auth.login.user);
    // The token comes in the fragment of the e-mail link; it is moved at
    // once into the history state, so it does not stay in the address bar
    // (nor in a bookmark, a screenshot or the history list).
    const fromLink = invitationToken(location.hash);
    const token = fromLink !== "" ? fromLink : stateToken(location.state);
    useEffect(() => {
        if (fromLink !== "")
            navigate(INVITATION_PATH, {
                replace: true,
                state: { token: fromLink },
            });
    }, [fromLink, navigate]);
    // What the page shows, for the token it was read for.
    const [loaded, setLoaded] = useState<{
        token: string;
        state: State;
    } | null>(null);
    const state: State =
        token === ""
            ? { kind: "invalid" }
            : loaded?.token === token
              ? loaded.state
              : { kind: "loading" };
    const setState = (next: State) => setLoaded({ token, state: next });
    const [form, setForm] = useState(EMPTY);
    const [fields, setFields] = useState<FieldErrors>({});
    const { busy, problem, run } = useRunner();

    useEffect(() => {
        if (token === "") return;
        const controller = new AbortController();
        previewInvitation(token, controller.signal)
            .then((result) => {
                if (result.kind === "aborted") return;
                setLoaded({
                    token,
                    state:
                        result.kind === "success"
                            ? { kind: "ready", preview: result.data.data }
                            : { kind: "invalid" },
                });
            })
            .catch(() => setLoaded({ token, state: { kind: "invalid" } }));
        return () => controller.abort();
    }, [token]);

    const accept = () =>
        void run(
            () =>
                dispatch(
                    acceptInvitation({ invitation: token, silent: true }),
                ).unwrap(),
            () => setState({ kind: "accepted" }),
        );

    const register = (event: React.SubmitEvent) => {
        event.preventDefault();
        setFields({});
        void run(
            () => registerInvited({ token, ...form }),
            () => {
                setForm(EMPTY);
                setState({ kind: "registered" });
            },
            setFields,
        );
    };

    const login = (next: string, nextState: unknown = null) =>
        navigate("/bejelentkezes", { state: { next, nextState } });

    const field = (name: keyof typeof EMPTY, type: string) => (
        <div className="space-y-1">
            <Label htmlFor={`invited-${name}`}>
                {t(`access.landing.${name}`)}
            </Label>
            <Input
                id={`invited-${name}`}
                type={type}
                autoComplete={type === "password" ? "new-password" : "off"}
                value={form[name]}
                aria-invalid={!!fields[name]}
                onChange={(e) => setForm({ ...form, [name]: e.target.value })}
            />
            <FieldErrorV2 error={fields[name] ?? undefined} />
        </div>
    );

    let body: React.ReactNode;
    if (state.kind === "loading") {
        body = <p>{t("access.loading")}</p>;
    } else if (state.kind === "invalid") {
        body = (
            <p data-testid="invitation-invalid">
                {t("access.landing.invalid")}
            </p>
        );
    } else if (state.kind === "accepted") {
        body = (
            <div className="space-y-4" data-testid="invitation-accepted">
                <p>{t("access.landing.accepted")}</p>
                <Button asChild>
                    <Link to="/adatbazis/lista">
                        {t("access.landing.open_companies")}
                    </Link>
                </Button>
            </div>
        );
    } else if (state.kind === "registered") {
        body = (
            <div className="space-y-4" data-testid="invitation-registered">
                <p>{t("access.landing.registered")}</p>
                <Button onClick={() => login("/adatbazis/lista")}>
                    {t("access.landing.login")}
                </Button>
            </div>
        );
    } else {
        const { preview } = state;
        const mine =
            (user?.email ?? "").toLowerCase() === preview.email.toLowerCase();
        body = (
            <div className="space-y-4">
                <div className="space-y-1">
                    <p className="font-medium">
                        {t("access.landing.company", {
                            company: preview.company_name,
                        })}
                    </p>
                    <p>
                        {t("access.landing.for_email", {
                            email: preview.email,
                        })}
                    </p>
                    <p className="text-muted-foreground text-sm">
                        {t("access.landing.expires", {
                            date: formatDateTime(preview.expires_at),
                        })}
                    </p>
                </div>
                <Problem message={problem} />
                {isLoggedIn && mine && (
                    <Button
                        disabled={busy}
                        onClick={accept}
                        data-testid="accept"
                    >
                        {t("access.landing.accept")}
                    </Button>
                )}
                {isLoggedIn && !mine && (
                    <div className="space-y-3" data-testid="wrong-email">
                        <p>
                            {t("access.landing.wrong_email", {
                                email: user?.email ?? "",
                            })}
                        </p>
                        <Button variant="outline" onClick={logout}>
                            {t("access.landing.logout")}
                        </Button>
                    </div>
                )}
                {!isLoggedIn && (
                    <>
                        <div className="space-y-2 rounded-lg border p-4">
                            <p>{t("access.landing.have_account")}</p>
                            <Button
                                variant="outline"
                                onClick={() =>
                                    login(INVITATION_PATH, { token })
                                }
                                data-testid="login"
                            >
                                {t("access.landing.login")}
                            </Button>
                        </div>
                        <form
                            onSubmit={register}
                            className="space-y-3 rounded-lg border p-4"
                            data-testid="register-form"
                        >
                            <p>{t("access.landing.new_account")}</p>
                            {field("first_name", "text")}
                            {field("last_name", "text")}
                            {field("password", "password")}
                            {field("password_confirm", "password")}
                            <Button type="submit" disabled={busy}>
                                {t("access.landing.register")}
                            </Button>
                        </form>
                    </>
                )}
            </div>
        );
    }

    return (
        <Card className="max-w-xl mx-auto">
            <CardHeader>
                <CardTitle>{t("access.landing.title")}</CardTitle>
            </CardHeader>
            <CardContent>{body}</CardContent>
        </Card>
    );
}
