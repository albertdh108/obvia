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

import type React from "react";
import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
    within,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";

const mocks = vi.hoisted(() => ({
    hash: "#tok_123",
    state: null as unknown,
    loggedIn: false,
    email: null as string | null,
    navigate: vi.fn(),
    logout: vi.fn(),
    dispatch: vi.fn(),
    preview: vi.fn(),
    register: vi.fn(),
    accept: null as unknown,
}));

vi.mock("react-router", () => ({
    useLocation: () => ({ hash: mocks.hash, state: mocks.state }),
    useNavigate: () => mocks.navigate,
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ isLoggedIn: mocks.loggedIn, logout: mocks.logout }),
}));
vi.mock("@/store/hooks.ts", () => ({
    useAppDispatch: () => mocks.dispatch,
    useAppSelector: (select: (state: unknown) => unknown) =>
        select({
            auth: {
                login: {
                    user: mocks.email === null ? null : { email: mocks.email },
                },
            },
        }),
}));
vi.mock("../lib/admin_service", () => ({
    previewInvitation: mocks.preview,
    registerInvited: mocks.register,
}));
vi.mock("../lib/admin_slice", () => ({
    acceptInvitation: (payload: unknown) => ({ kind: "accept", payload }),
}));

import InvitationLanding from "./InvitationLanding";

// Any key of the screens, checked by the screens' own types.
const t = i18n.t.bind(i18n) as unknown as (
    key: string,
    options?: Record<string, unknown>,
) => string;

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});
const gone = {
    kind: "http_error",
    status: 410,
    body: { error: { message: "gone" } },
};
const PREVIEW = {
    company_name: "Garage Test",
    email: "invited@example.com",
    expires_at: "2026-12-25T10:00:00Z",
};

beforeEach(() => {
    mocks.hash = "#tok_123";
    mocks.state = null;
    mocks.loggedIn = false;
    mocks.email = null;
    mocks.navigate.mockReset();
    mocks.logout.mockReset();
    mocks.dispatch.mockReset();
    mocks.preview.mockReset();
    mocks.register.mockReset();
    mocks.preview.mockResolvedValue(ok(PREVIEW));
    mocks.accept = ok({ message: "accepted" });
    mocks.dispatch.mockImplementation(() => ({
        unwrap: async () => mocks.accept,
    }));
});
afterEach(cleanup);

describe("the invitation page", () => {
    it("is invalid without a token, and asks the server nothing", () => {
        mocks.hash = "";
        render(<InvitationLanding />);
        expect(screen.getByTestId("invitation-invalid")).toBeInTheDocument();
        expect(mocks.preview).not.toHaveBeenCalled();
    });

    it("moves the token out of the address bar into the history state", async () => {
        render(<InvitationLanding />);
        expect(mocks.navigate).toHaveBeenCalledWith("/meghivas", {
            replace: true,
            state: { token: "tok_123" },
        });
        // After the move: the token is read from the state.
        cleanup();
        mocks.navigate.mockReset();
        mocks.hash = "";
        mocks.state = { token: "tok_state" };
        render(<InvitationLanding />);
        await screen.findByTestId("register-form");
        expect(
            mocks.preview.mock.calls[mocks.preview.mock.calls.length - 1][0],
        ).toBe("tok_state");
        expect(mocks.navigate).not.toHaveBeenCalled();
    });

    it("is invalid when the server refuses the token", async () => {
        mocks.preview.mockResolvedValue(gone);
        render(<InvitationLanding />);
        expect(
            await screen.findByTestId("invitation-invalid"),
        ).toBeInTheDocument();
        expect(mocks.preview.mock.calls[0][0]).toBe("tok_123");
    });

    it("shows the invitation and offers register or log in when logged out", async () => {
        render(<InvitationLanding />);
        expect(
            await screen.findByText(
                t("access.landing.company", { company: "Garage Test" }),
            ),
        ).toBeInTheDocument();
        expect(
            screen.getByText(
                t("access.landing.for_email", { email: "invited@example.com" }),
            ),
        ).toBeInTheDocument();
        expect(screen.getByTestId("register-form")).toBeInTheDocument();
        expect(screen.queryByTestId("accept")).toBeNull();
        fireEvent.click(screen.getByTestId("login"));
        expect(mocks.navigate).toHaveBeenCalledWith("/bejelentkezes", {
            state: { next: "/meghivas", nextState: { token: "tok_123" } },
        });
    });

    it("registers a new account and joins", async () => {
        mocks.register.mockResolvedValue({
            kind: "success",
            status: 201,
            data: { data: { message: "ok" } },
        });
        render(<InvitationLanding />);
        const form = within(await screen.findByTestId("register-form"));
        const type = (key: string, value: string) =>
            fireEvent.change(form.getByLabelText(t(`access.landing.${key}`)), {
                target: { value },
            });
        type("first_name", "Ann");
        type("last_name", "Test");
        type("password", "Secret-12345");
        type("password_confirm", "Secret-12345");
        fireEvent.click(
            form.getByRole("button", { name: t("access.landing.register") }),
        );
        expect(
            await screen.findByTestId("invitation-registered"),
        ).toBeInTheDocument();
        expect(mocks.register.mock.calls[0][0]).toEqual({
            token: "tok_123",
            first_name: "Ann",
            last_name: "Test",
            password: "Secret-12345",
            password_confirm: "Secret-12345",
        });
    });

    it("tells an existing account to log in, and shows field errors", async () => {
        mocks.register.mockResolvedValueOnce({
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "check the fields",
                    fields: { password: "too short" },
                },
            },
        });
        mocks.register.mockResolvedValueOnce({
            kind: "http_error",
            status: 409,
            body: { error: { message: "An account exists: log in to accept" } },
        });
        render(<InvitationLanding />);
        const form = within(await screen.findByTestId("register-form"));
        const submit = form.getByRole("button", {
            name: t("access.landing.register"),
        });
        fireEvent.click(submit);
        expect(await form.findByText("too short")).toBeInTheDocument();
        await waitFor(() => expect(submit).toBeEnabled());
        fireEvent.click(submit);
        await waitFor(() =>
            expect(screen.getByTestId("problem")).toHaveTextContent(
                "An account exists: log in to accept",
            ),
        );
    });

    it("accepts as the logged-in invited address", async () => {
        mocks.loggedIn = true;
        mocks.email = "Invited@example.com";
        render(<InvitationLanding />);
        fireEvent.click(await screen.findByTestId("accept"));
        expect(
            await screen.findByTestId("invitation-accepted"),
        ).toBeInTheDocument();
        expect(mocks.dispatch.mock.calls[0][0]).toEqual({
            kind: "accept",
            payload: { invitation: "tok_123", silent: true },
        });
        expect(screen.queryByTestId("register-form")).toBeNull();
    });

    it("asks another logged-in address to log out", async () => {
        mocks.loggedIn = true;
        mocks.email = "other@example.com";
        render(<InvitationLanding />);
        const wrong = within(await screen.findByTestId("wrong-email"));
        expect(
            wrong.getByText(
                t("access.landing.wrong_email", { email: "other@example.com" }),
            ),
        ).toBeInTheDocument();
        fireEvent.click(
            wrong.getByRole("button", { name: t("access.landing.logout") }),
        );
        expect(mocks.logout).toHaveBeenCalled();
        expect(screen.queryByTestId("accept")).toBeNull();
    });

    it("shows the refusal when the invitation is no longer valid at accept", async () => {
        mocks.loggedIn = true;
        mocks.email = "invited@example.com";
        mocks.accept = gone;
        render(<InvitationLanding />);
        fireEvent.click(await screen.findByTestId("accept"));
        await waitFor(() =>
            expect(screen.getByTestId("problem")).toHaveTextContent("gone"),
        );
    });
});
