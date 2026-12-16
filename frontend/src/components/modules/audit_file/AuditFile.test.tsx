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
import AuditFile from "./AuditFile";
import { xafPath } from "./lib/service";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    download: null as unknown,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/modules/fiscal_years/lib/slice", () => ({
    select_list: (payload: unknown) => ({ kind: "years", payload }),
}));
vi.mock("@/components/modules/annual_accounts/lib/slice", () => ({
    downloadFile: (payload: unknown) => ({ kind: "download", payload }),
}));

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.download = {
        kind: "success",
        status: 200,
        data: new Blob(["<auditfile/>"]),
    };
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () =>
            action.kind === "download"
                ? mocks.download
                : {
                      kind: "success",
                      status: 200,
                      data: {
                          data: [
                              { value: "fy-2027", title: "2027" },
                              { value: "fy-2026", title: "2026" },
                          ],
                      },
                  },
    }));
    URL.createObjectURL = vi.fn(() => "blob:x");
    URL.revokeObjectURL = vi.fn();
});
afterEach(cleanup);

describe("XAF audit file (NL)", () => {
    it("builds the path with an optional period", () => {
        expect(xafPath("fy 1")).toBe(
            "/api/audit_file/xaf?fiscal_year_id=fy%201",
        );
        expect(xafPath("fy", "2027-01-01", "2027-03-31")).toBe(
            "/api/audit_file/xaf?fiscal_year_id=fy&period_start=2027-01-01&period_end=2027-03-31",
        );
    });

    it("downloads the file of the first fiscal year, or of a period", async () => {
        render(<AuditFile />);
        const button = screen.getByRole("button", { name: /Auditfájl/ });
        await waitFor(() => expect(button).toBeEnabled());
        fireEvent.click(button);
        await waitFor(() => expect(calls("download")).toHaveLength(1));
        expect(calls("download")[0].payload).toEqual({
            path: "/api/audit_file/xaf?fiscal_year_id=fy-2027",
        });
        fireEvent.change(screen.getByLabelText("Ettől"), {
            target: { value: "2027-04-01" },
        });
        fireEvent.change(screen.getByLabelText("Eddig"), {
            target: { value: "2027-06-30" },
        });
        fireEvent.click(button);
        await waitFor(() => expect(calls("download")).toHaveLength(2));
        expect(calls("download")[1].payload).toEqual({
            path: "/api/audit_file/xaf?fiscal_year_id=fy-2027&period_start=2027-04-01&period_end=2027-06-30",
        });
        expect(screen.queryByRole("alert")).toBeNull();
    });

    it("shows why the file is refused", async () => {
        mocks.download = {
            kind: "http_error",
            status: 403,
            body: {
                error: {
                    message:
                        "Ezt csak a cég tulajdonosa vagy könyvelője teheti meg",
                },
            },
        };
        render(<AuditFile />);
        const button = screen.getByRole("button", { name: /Auditfájl/ });
        await waitFor(() => expect(button).toBeEnabled());
        fireEvent.click(button);
        expect(await screen.findByRole("alert")).toHaveTextContent(
            "tulajdonosa vagy könyvelője",
        );
    });

    it("shows the field errors of a period", async () => {
        mocks.download = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Hibás adatok",
                    fields: {
                        period_start: "Az időszak nem esik az üzleti évbe",
                    },
                },
            },
        };
        render(<AuditFile />);
        const button = screen.getByRole("button", { name: /Auditfájl/ });
        await waitFor(() => expect(button).toBeEnabled());
        fireEvent.click(button);
        expect(await screen.findByRole("alert")).toHaveTextContent(
            "Az időszak nem esik az üzleti évbe",
        );
    });
});
