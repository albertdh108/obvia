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
    responses: {} as Record<string, unknown>,
    admin: true,
    active: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../access/lib/use_access", () => ({
    useCan: (module: string, action: string) =>
        mocks.admin || !(module === "integrations" && action === "administer"),
    useAccess: () => ({}),
    moduleActive: (_access: unknown, module: string) =>
        module === "mcp" && mocks.active,
}));
vi.mock("./lib/service", async (original) => {
    const actual = await original<typeof import("./lib/service")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listMcpSettings: action("mcp"),
        saveMcpSetting: action("save_mcp"),
    };
});

import Mcp from "./Mcp";
import { mcpClientConfig, type McpSettings } from "./lib/service";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const SETTINGS: McpSettings = {
    endpoint: "https://erp.example.com/mcp",
    protocol_versions: ["2026-07-28", "2025-11-25"],
    integrations: [
        {
            integration_id: "i1",
            integration_name: "Shop",
            enabled: false,
            write_tools: false,
            updated_at: null,
        },
    ],
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.admin = true;
    mocks.active = true;
    mocks.responses = { mcp: ok(SETTINGS) };
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind],
    }));
});

afterEach(cleanup);

describe("Settings > Integrations > MCP server", () => {
    it("is not shown while the app is off", () => {
        mocks.active = false;
        render(<Mcp />);
        expect(screen.queryByTestId("mcp-card")).toBeNull();
        expect(calls("mcp")).toHaveLength(0);
    });

    it("shows the client configuration with a placeholder, never a key", async () => {
        render(<Mcp />);
        const config = await screen.findByTestId("mcp-config");
        const parsed = JSON.parse(config.textContent ?? "");
        expect(parsed.mcpServers.obvia.url).toBe("https://erp.example.com/mcp");
        expect(parsed.mcpServers.obvia.type).toBe("http");
        expect(parsed.mcpServers.obvia.headers.Authorization).toMatch(
            /^Bearer </,
        );
        expect(config.textContent).not.toContain("obv_");
    });

    it("turns MCP on, and the write tools only after it", async () => {
        mocks.responses.save_mcp = ok({
            ...SETTINGS,
            integrations: [{ ...SETTINGS.integrations[0], enabled: true }],
        });
        render(<Mcp />);
        const write = await screen.findByTestId("mcp-write-Shop");
        expect(write).toBeDisabled();
        fireEvent.click(screen.getByTestId("mcp-enabled-Shop"));
        await waitFor(() => expect(calls("save_mcp")).toHaveLength(1));
        expect(calls("save_mcp")[0].payload).toMatchObject({
            integration_id: "i1",
            enabled: true,
            write_tools: false,
        });
        await waitFor(() =>
            expect(screen.getByTestId("mcp-write-Shop")).not.toBeDisabled(),
        );
        mocks.responses.save_mcp = ok({
            ...SETTINGS,
            integrations: [
                {
                    ...SETTINGS.integrations[0],
                    enabled: true,
                    write_tools: true,
                },
            ],
        });
        fireEvent.click(screen.getByTestId("mcp-write-Shop"));
        await waitFor(() => expect(calls("save_mcp")).toHaveLength(2));
        expect(calls("save_mcp")[1].payload).toMatchObject({
            enabled: true,
            write_tools: true,
        });
    });

    it("turning MCP off takes the write tools off too", async () => {
        mocks.responses.mcp = ok({
            ...SETTINGS,
            integrations: [
                {
                    ...SETTINGS.integrations[0],
                    enabled: true,
                    write_tools: true,
                },
            ],
        });
        mocks.responses.save_mcp = ok(SETTINGS);
        render(<Mcp />);
        fireEvent.click(await screen.findByTestId("mcp-enabled-Shop"));
        await waitFor(() => expect(calls("save_mcp")).toHaveLength(1));
        expect(calls("save_mcp")[0].payload).toMatchObject({
            enabled: false,
            write_tools: false,
        });
    });

    it("lets others only look", async () => {
        mocks.admin = false;
        render(<Mcp />);
        expect(await screen.findByTestId("mcp-enabled-Shop")).toBeDisabled();
        expect(screen.getByTestId("mcp-write-Shop")).toBeDisabled();
    });

    it("builds the configuration most MCP clients read", () => {
        expect(
            JSON.parse(mcpClientConfig("https://x.example/mcp", "KEY")),
        ).toEqual({
            mcpServers: {
                obvia: {
                    type: "http",
                    url: "https://x.example/mcp",
                    headers: { Authorization: "Bearer KEY" },
                },
            },
        });
    });
});
