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
    denied: [] as string[],
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../vat_returns/lib/helpers", () => ({ saveBlob: mocks.save }));
vi.mock("../access/lib/use_access", () => ({
    useCan: (_module: string, action: string) => !mocks.denied.includes(action),
}));
vi.mock("./lib/service", async (original) => {
    const actual = await original<typeof import("./lib/service")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listTargets: action("targets"),
        listJobs: action("jobs"),
        getJob: action("get"),
        saveMapping: action("mapping"),
        testJob: action("test"),
        executeJob: action("execute"),
        deleteJob: action("delete"),
        downloadErrors: action("errors"),
        downloadExample: action("example"),
        listTemplates: action("templates"),
        saveTemplate: action("save_template"),
        listConnections: action("connections"),
        saveConnection: action("save_connection"),
        deleteConnection: action("delete_connection"),
        checkConnection: action("check"),
        fetchOdoo: action("fetch"),
        uploadFile: action("upload"),
    };
});

import DataImport from "./DataImport";
import type { Job, JobDetail, Target } from "./lib/service";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const FIELDS = [
    { key: "external_id", required: false, kind: "text", example: "c1" },
    { key: "name", required: true, kind: "text", example: "Proef BV" },
    { key: "email", required: false, kind: "text", example: "a@b.test" },
];

const TARGETS: Target[] = [
    {
        key: "contacts",
        fields: FIELDS,
        available: true,
        allowed: true,
        tabular: true,
        from_odoo: true,
        source_model: "res.partner",
    },
    {
        key: "stock",
        fields: [],
        available: false,
        allowed: true,
        tabular: true,
        from_odoo: true,
        source_model: "stock.quant",
    },
];

function job(extra: Partial<Job>): Job {
    return {
        id: "j1",
        target: "contacts",
        source: "file",
        source_system: "import",
        status: "uploaded",
        file_name: "contacts.csv",
        file_format: "csv",
        file_size: 120,
        options: {},
        columns: ["Naam", "Mail", "Extra"],
        preview: [["Proef BV", "a@b.test", "x"]],
        row_count: 1,
        mapping: { name: 0, email: 1 },
        odoo_model: null,
        summary: null,
        error_count: 0,
        error: null,
        created_by: "Ann Admin",
        created_at: "2026-12-25T10:00:00Z",
        finished_at: null,
        file_deleted: false,
        ...extra,
    };
}

const detail = (extra: Partial<Job>, errors: JobDetail["errors"] = []) =>
    ok({ job: job(extra), errors, fields: FIELDS });

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.denied = [];
    mocks.responses = {
        targets: ok(TARGETS),
        jobs: ok([job({})]),
        get: detail({}),
    };
    mocks.dispatch.mockReset();
    mocks.save.mockReset();
    mocks.toast.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
});

afterEach(cleanup);

async function openJob() {
    fireEvent.click(await screen.findByTestId("job-row"));
    return screen.findByTestId("job");
}

describe("the data import screen", () => {
    it("offers only the targets that can be used", async () => {
        render(<DataImport />);
        await screen.findByTestId("job-row");
        const options = Array.from(
            (screen.getByTestId("target") as HTMLSelectElement).options,
        ).map((o) => o.value);
        expect(options).toEqual(["contacts"]);
    });

    it("uploads the chosen file with the target and source", async () => {
        mocks.responses.upload = ok(job({ id: "j2" }));
        render(<DataImport />);
        await screen.findByTestId("job-row");
        expect(screen.getByTestId("upload")).toBeDisabled();
        const file = new File(["Naam\nProef BV\n"], "c.csv", {
            type: "text/csv",
        });
        fireEvent.change(screen.getByTestId("source-system"), {
            target: { value: "odoo" },
        });
        fireEvent.change(screen.getByTestId("source-name"), {
            target: { value: "odoo.example.test/proef" },
        });
        fireEvent.change(screen.getByTestId("import-file"), {
            target: { files: [file] },
        });
        fireEvent.click(screen.getByTestId("upload"));
        await waitFor(() => expect(calls("upload")).toHaveLength(1));
        expect(calls("upload")[0].payload).toMatchObject({
            file,
            target: "contacts",
            source_system: "odoo",
            source_name: "odoo.example.test/proef",
        });
        await waitFor(() =>
            expect(calls("get").slice(-1)[0]?.payload).toMatchObject({
                id: "j2",
            }),
        );
    });

    it("maps a column, saves the mapping before a test", async () => {
        mocks.responses.mapping = ok(job({ mapping: { name: 0, email: 2 } }));
        render(<DataImport />);
        await openJob();
        expect(screen.getByTestId("map-0")).toHaveValue("name");
        expect(screen.getByTestId("map-2")).toHaveValue("");
        expect(screen.queryByTestId("save-mapping")).toBeNull();
        fireEvent.change(screen.getByTestId("map-2"), {
            target: { value: "email" },
        });
        // The email moved: column 1 no longer imported.
        expect(screen.getByTestId("map-1")).toHaveValue("");
        expect(screen.getByTestId("test")).toBeDisabled();
        fireEvent.click(screen.getByTestId("save-mapping"));
        await waitFor(() => expect(calls("mapping")).toHaveLength(1));
        expect(calls("mapping")[0].payload).toMatchObject({
            id: "j1",
            mapping: { name: 0, email: 2 },
        });
    });

    it("names a required field without a column and blocks the test", async () => {
        mocks.responses.get = detail({ mapping: { email: 1 } });
        render(<DataImport />);
        await openJob();
        expect(screen.getByTestId("missing")).toHaveTextContent("Név");
        expect(screen.getByTestId("test")).toBeDisabled();
    });

    it("executes only a tested job, after confirmation", async () => {
        mocks.responses.get = detail({
            status: "tested",
            summary: {
                rows: 1,
                created: 1,
                updated: 0,
                unchanged: 0,
                errors: 0,
                warnings: 0,
                committed: false,
            },
        });
        mocks.responses.execute = ok(job({ status: "running" }));
        const confirm = vi.fn(() => true);
        window.confirm = confirm;
        render(<DataImport />);
        await openJob();
        expect(screen.getByTestId("summary")).toBeInTheDocument();
        fireEvent.click(screen.getByTestId("execute"));
        await waitFor(() => expect(calls("execute")).toHaveLength(1));
        expect(confirm).toHaveBeenCalled();
    });

    it("shows the error rows and downloads the report", async () => {
        mocks.responses.get = detail({ status: "invalid", error_count: 1 }, [
            {
                row_number: 2,
                level: "error",
                field: "name",
                message: "A név kötelező",
                value: "",
            },
        ]);
        mocks.responses.errors = {
            kind: "success",
            status: 200,
            data: { blob: new Blob(["csv"]), headers: new Headers() },
        };
        render(<DataImport />);
        await openJob();
        expect(screen.getAllByTestId("error-row")).toHaveLength(1);
        expect(screen.getByTestId("execute")).toBeDisabled();
        fireEvent.click(screen.getByTestId("report"));
        await waitFor(() => expect(mocks.save).toHaveBeenCalled());
        expect(mocks.save.mock.calls[0][1]).toBe("import-contacts-errors.csv");
    });

    it("hides the actions the user may not do", async () => {
        mocks.denied = ["create", "post", "delete", "administer"];
        render(<DataImport />);
        await openJob();
        expect(screen.queryByTestId("upload")).toBeNull();
        expect(screen.queryByTestId("test")).toBeNull();
        expect(screen.queryByTestId("execute")).toBeNull();
        expect(screen.queryByTestId("delete-job")).toBeNull();
        expect(screen.queryByTestId("odoo-api_key")).toBeNull();
        expect(screen.getByTestId("map-0")).toBeDisabled();
    });

    it("saves an Odoo connection and reads from it", async () => {
        mocks.responses.connections = ok([
            {
                id: "c1",
                name: "Oude Odoo",
                url: "https://odoo.example.test",
                database: "proef",
                login: "admin@example.test",
                last_checked_at: null,
                last_check: null,
            },
        ]);
        mocks.responses.fetch = ok(job({ id: "j3", status: "fetching" }));
        render(<DataImport />);
        await screen.findByTestId("connection-row");
        fireEvent.change(screen.getByTestId("odoo-api_key"), {
            target: { value: "k" },
        });
        expect(screen.getByTestId("odoo-api_key")).toHaveAttribute(
            "type",
            "password",
        );
        fireEvent.click(screen.getByTestId("save-connection"));
        await waitFor(() => expect(calls("save_connection")).toHaveLength(1));
        expect(calls("save_connection")[0].payload).toMatchObject({
            api_key: "k",
        });
        fireEvent.change(screen.getByTestId("connection"), {
            target: { value: "c1" },
        });
        fireEvent.click(screen.getByTestId("fetch-odoo"));
        await waitFor(() => expect(calls("fetch")).toHaveLength(1));
        expect(calls("fetch")[0].payload).toMatchObject({
            connection_id: "c1",
            target: "contacts",
        });
    });
});
