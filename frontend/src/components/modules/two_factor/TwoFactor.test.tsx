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

import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    logout: vi.fn(),
    download: vi.fn(),
    responses: {} as Record<string, unknown>,
    needed: null as string | null,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ logout: mocks.logout }),
}));
vi.mock("@/components/modules/access/lib/use_access", () => ({
    useAccess: () => ({
        status: "ready",
        data: {
            two_factor: { on: false, passed: false, needed: mocks.needed },
        },
        can: () => true,
    }),
    refreshAccess: vi.fn(),
}));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        twoFactorStatus: action("status"),
        twoFactorStart: action("setup"),
        twoFactorConfirm: action("confirm"),
        twoFactorRenewCodes: action("renew"),
        twoFactorDisable: action("disable"),
    };
});
vi.mock("./lib/codes", async (importOriginal) => ({
    ...(await importOriginal<typeof import("./lib/codes")>()),
    downloadRecoveryCodes: mocks.download,
}));

import { TwoFactorGate } from "./TwoFactorGate";
import { refreshAccess } from "@/components/modules/access/lib/use_access";
import TwoFactorSettings from "./TwoFactorSettings";

const t = i18n.t.bind(i18n) as unknown as (
    key: string,
    options?: Record<string, unknown>,
) => string;
const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});
const CODES = ["AAAA-BBBB-CCCC", "DDDD-EEEE-FFFF"];
const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

function typeCode(code: string) {
    const input = document.querySelector<HTMLInputElement>(
        "input[data-input-otp]",
    );
    if (input === null) throw new Error("no code input");
    fireEvent.change(input, { target: { value: code } });
}

function typePassword(password: string) {
    fireEvent.change(screen.getByLabelText(t("two_factor.password")), {
        target: { value: password },
    });
}

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.logout.mockReset();
    mocks.download.mockReset();
    mocks.needed = null;
    vi.mocked(refreshAccess).mockClear();
    mocks.responses = {
        status: ok({
            on: false,
            required: true,
            passed: false,
            recovery_codes_left: 0,
        }),
        setup: ok({
            secret: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
            uri: "otpauth://totp/Obvia:owner%40example.com?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Obvia",
        }),
        confirm: ok({ recovery_codes: CODES }),
    };
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind],
    }));
});
afterEach(cleanup);

describe("TwoFactorGate", () => {
    it("lets the pages through when nothing is needed", () => {
        render(
            <TwoFactorGate>
                <div>page</div>
            </TwoFactorGate>,
        );
        expect(screen.getByText("page")).toBeInTheDocument();
    });

    it("asks to log in again when this login did not use the second factor", () => {
        mocks.needed = "login";
        render(
            <TwoFactorGate>
                <div>page</div>
            </TwoFactorGate>,
        );
        expect(screen.queryByText("page")).toBeNull();
        fireEvent.click(screen.getByText(t("two_factor.login_again")));
        expect(mocks.logout).toHaveBeenCalled();
    });

    it("asks the server again whether the role still requires it", async () => {
        mocks.needed = "setup";
        mocks.responses.status = ok({
            on: false,
            required: false,
            passed: false,
            recovery_codes_left: 0,
        });
        render(
            <TwoFactorGate>
                <div>page</div>
            </TwoFactorGate>,
        );
        await waitFor(() => expect(refreshAccess).toHaveBeenCalledWith(true));
    });

    it("sets the second factor up: key, code, recovery codes once, then log in again", async () => {
        mocks.needed = "setup";
        render(
            <TwoFactorGate>
                <div>page</div>
            </TwoFactorGate>,
        );
        expect(screen.queryByText("page")).toBeNull();
        expect(screen.getByTestId("two-factor-required")).toBeInTheDocument();
        // The password first: without it, no start.
        expect(screen.getByText(t("two_factor.start"))).toBeDisabled();
        typePassword("correct horse");
        fireEvent.click(screen.getByText(t("two_factor.start")));
        await screen.findByTestId("two-factor-setup");
        expect(calls("setup")[0].payload).toMatchObject({
            password: "correct horse",
        });
        expect(screen.getByTestId("setup-key")).toHaveTextContent(
            "JBSW Y3DP EHPK 3PXP JBSW Y3DP EHPK 3PXP",
        );
        expect(document.querySelector("svg")).not.toBeNull();
        typeCode("123456");
        fireEvent.click(screen.getByText(t("two_factor.confirm")));
        await screen.findByTestId("recovery-codes");
        expect(calls("confirm")[0].payload).toMatchObject({
            code: "123456",
            password: "correct horse",
        });
        for (const code of CODES)
            expect(screen.getByText(code)).toBeInTheDocument();
        fireEvent.click(screen.getByText(t("two_factor.download")));
        expect(mocks.download).toHaveBeenCalledWith(
            expect.stringContaining(CODES.join("\n")),
            "obvia-recovery-codes.txt",
        );
        const done = screen.getByText(t("two_factor.done_login"));
        expect(done).toBeDisabled();
        fireEvent.click(screen.getByRole("checkbox"));
        expect(done).toBeEnabled();
        fireEvent.click(done);
        expect(mocks.logout).toHaveBeenCalled();
    });

    it("shows the server's refusal of a wrong code and stays on the setup", async () => {
        mocks.needed = "setup";
        mocks.responses.confirm = {
            kind: "http_error",
            status: 422,
            body: { error: { message: "Hibás kétlépcsős azonosító kód!" } },
        };
        render(
            <TwoFactorGate>
                <div>page</div>
            </TwoFactorGate>,
        );
        typePassword("correct horse");
        fireEvent.click(screen.getByText(t("two_factor.start")));
        await screen.findByTestId("two-factor-setup");
        typeCode("000000");
        fireEvent.click(screen.getByText(t("two_factor.confirm")));
        await screen.findByTestId("problem");
        expect(screen.queryByTestId("recovery-codes")).toBeNull();
    });
});

describe("TwoFactorSettings", () => {
    it("offers no turning off while the role requires it", async () => {
        mocks.responses.status = ok({
            on: true,
            required: true,
            passed: true,
            recovery_codes_left: 7,
        });
        render(<TwoFactorSettings />);
        await screen.findByTestId("two-factor-on");
        expect(
            screen.getByText(t("two_factor.codes_left", { count: 7 })),
        ).toBeInTheDocument();
        expect(
            screen.getByText(t("two_factor.required_note")),
        ).toBeInTheDocument();
        expect(screen.queryByText(t("settings.disable_two_factor"))).toBeNull();
    });

    it("turns it off with a code when no role requires it", async () => {
        mocks.responses.status = ok({
            on: true,
            required: false,
            passed: true,
            recovery_codes_left: 10,
        });
        mocks.responses.disable = ok({ message: "ok" });
        render(<TwoFactorSettings />);
        await screen.findByTestId("two-factor-on");
        fireEvent.click(screen.getByText(t("settings.disable_two_factor")));
        typeCode("654321");
        fireEvent.click(screen.getByText(t("common.confirm")));
        await waitFor(() =>
            expect(calls("disable")[0].payload).toMatchObject({
                code: "654321",
            }),
        );
    });

    it("gives new recovery codes after a code", async () => {
        mocks.responses.status = ok({
            on: true,
            required: true,
            passed: true,
            recovery_codes_left: 1,
        });
        mocks.responses.renew = ok({ recovery_codes: CODES });
        render(<TwoFactorSettings />);
        await screen.findByTestId("two-factor-on");
        fireEvent.click(screen.getByText(t("two_factor.new_codes")));
        typeCode("111111");
        fireEvent.click(screen.getByText(t("common.confirm")));
        await screen.findByTestId("recovery-codes");
        expect(screen.getByText(CODES[0])).toBeInTheDocument();
    });

    it("offers the setup when it is off", async () => {
        mocks.responses.status = ok({
            on: false,
            required: false,
            passed: false,
            recovery_codes_left: 0,
        });
        render(<TwoFactorSettings />);
        await screen.findByTestId("two-factor-off");
        fireEvent.click(screen.getByText(t("settings.enable_two_factor")));
        expect(screen.getByText(t("two_factor.start"))).toBeInTheDocument();
    });
});
