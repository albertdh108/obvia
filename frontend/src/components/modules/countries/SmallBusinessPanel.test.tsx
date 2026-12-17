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
import SmallBusinessPanel from "./SmallBusinessPanel";
import type { SmallBusiness } from "./lib/schemas";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
}));

vi.mock("@/store/hooks", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
vi.mock("./lib/slice", () => ({
    smallBusiness: () => ({ kind: "get" }),
    saveSmallBusiness: (payload: unknown) => ({ kind: "save", payload }),
}));

const KOR: SmallBusiness = {
    available: true,
    enabled: false,
    start_date: null,
    year: 2027,
    limit: "20000.00",
    turnover: "12500.00",
    remaining: "7500.00",
    limit_reached: false,
};

function answer(status: SmallBusiness) {
    mocks.dispatch.mockImplementation(() => ({
        unwrap: async () => ({ kind: "success", data: { data: status } }),
    }));
}

describe("small business exemption (KOR)", () => {
    beforeEach(() => mocks.dispatch.mockReset());
    afterEach(cleanup);

    it("shows the turnover against the limit and saves the start date", async () => {
        answer(KOR);
        render(<SmallBusinessPanel />);
        const turnover = await screen.findByTestId("small-business-turnover");
        expect(turnover).toHaveTextContent("2027");
        expect(turnover).toHaveTextContent(/12.500,00|12 500,00|12,500.00/);
        expect(screen.queryByTestId("small-business-limit")).toBeNull();

        fireEvent.click(screen.getByRole("checkbox"));
        fireEvent.change(screen.getByLabelText("Kezdőnap"), {
            target: { value: "2027-01-01" },
        });
        answer({ ...KOR, enabled: true, start_date: "2027-01-01" });
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: true,
                        start_date: "2027-01-01",
                        end_date: null,
                    },
                },
            }),
        );
    });

    it("turns the exemption off with its last day and lists the periods", async () => {
        answer({
            ...KOR,
            enabled: true,
            start_date: "2027-07-01",
            periods: [
                { start_date: "2026-01-01", end_date: "2026-06-30" },
                { start_date: "2027-07-01", end_date: null },
            ],
        });
        render(<SmallBusinessPanel />);
        const periods = await screen.findByTestId("small-business-periods");
        expect(periods).toHaveTextContent("2026-01-01");
        expect(periods).toHaveTextContent("2026-06-30");
        expect(periods).toHaveTextContent("2027-07-01");
        // The last day is asked only when the exemption is turned off.
        expect(screen.queryByLabelText("A mentesség utolsó napja")).toBeNull();
        fireEvent.click(screen.getByRole("checkbox"));
        fireEvent.change(screen.getByLabelText("A mentesség utolsó napja"), {
            target: { value: "2027-09-30" },
        });
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: false,
                        start_date: "2027-07-01",
                        end_date: "2027-09-30",
                    },
                },
            }),
        );
    });

    it("warns when the turnover reached the limit", async () => {
        answer({
            ...KOR,
            enabled: true,
            start_date: "2027-01-01",
            turnover: "20000.00",
            remaining: "0.00",
            limit_reached: true,
        });
        render(<SmallBusinessPanel />);
        expect(
            await screen.findByTestId("small-business-limit"),
        ).toBeInTheDocument();
    });

    it("shows nothing when the company's pack has no exemption", async () => {
        answer({ ...KOR, available: false, limit: null, remaining: null });
        const { container } = render(<SmallBusinessPanel />);
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalled());
        expect(container).toBeEmptyDOMElement();
    });
});
