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

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    save: vi.fn(),
    responses: {} as Record<string, unknown>,
    exports: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../vat_returns/lib/helpers", () => ({ saveBlob: mocks.save }));
vi.mock("../access/lib/use_access", () => ({
    useCan: () => mocks.exports,
}));
vi.mock("./lib/service", async (original) => {
    const actual = await original<typeof import("./lib/service")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listExports: action("list"),
        startExport: action("start"),
        downloadExport: action("download"),
    };
});

import DataExport from "./DataExport";
import type { DataExport as Export } from "./lib/service";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

function entry(extra: Partial<Export>): Export {
    return {
        id: "x1",
        requested_by_id: "u1",
        requested_by: "Ann Admin",
        mine: true,
        status: "done",
        size_bytes: 2_500_000,
        sha256: "ab".repeat(32),
        error: null,
        created_at: "2026-12-25T10:00:00Z",
        finished_at: "2026-12-25T10:01:00Z",
        expires_at: "2026-12-26T10:01:00Z",
        downloads: 0,
        ...extra,
    };
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.exports = true;
    mocks.responses = { list: ok([entry({})]) };
    mocks.dispatch.mockReset();
    mocks.save.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
});

afterEach(cleanup);

describe("the full data export", () => {
    it("starts an export without PDFs", async () => {
        mocks.responses.start = ok({ id: "x2" });
        render(<DataExport />);
        await screen.findByTestId("export-row");
        fireEvent.click(screen.getByTestId("with-pdfs"));
        fireEvent.click(screen.getByTestId("start-export"));
        await waitFor(() => expect(calls("start")).toHaveLength(1));
        expect(calls("start")[0].payload).toMatchObject({ with_pdfs: false });
    });

    it("downloads only the user's own finished export", async () => {
        mocks.responses.list = ok([
            entry({}),
            entry({ id: "x0", mine: false, requested_by: "Eve Accountant" }),
            entry({ id: "x3", status: "running", size_bytes: null }),
        ]);
        mocks.responses.download = ok({
            blob: new Blob(["zip"]),
            headers: new Headers(),
        });
        render(<DataExport />);
        const rows = await screen.findAllByTestId("export-row");
        expect(rows).toHaveLength(3);
        expect(rows[0]).toHaveTextContent("2.4 MB");
        expect(screen.getAllByTestId("download-export")).toHaveLength(1);
        // One running: no second one.
        expect(screen.getByTestId("start-export")).toBeDisabled();
        fireEvent.click(screen.getByTestId("download-export"));
        await waitFor(() => expect(mocks.save).toHaveBeenCalled());
        expect(calls("download")[0].payload).toMatchObject({ id: "x1" });
        expect(mocks.save.mock.calls[0][1]).toBe("obvia-export-2026-12-25.zip");
    });

    it("shows no start button without the export permission", async () => {
        mocks.exports = false;
        render(<DataExport />);
        await screen.findByTestId("export-row");
        expect(screen.queryByTestId("start-export")).toBeNull();
        expect(screen.queryByTestId("download-export")).toBeNull();
    });
});
