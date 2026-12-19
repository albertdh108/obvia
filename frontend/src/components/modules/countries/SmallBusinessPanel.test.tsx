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
import { beforeBooksYearToAsk, previousYearToAsk } from "./lib/previousYear";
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
    books: { from: "2026-01-01", entered: [] },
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
                        previous_year_turnover: null,
                        before_books_turnover: null,
                        limit_crossed: false,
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
                        previous_year_turnover: null,
                        before_books_turnover: null,
                        limit_crossed: false,
                    },
                },
            }),
        );
    });

    it("asks the previous year's turnover when the books do not cover it", async () => {
        const status: SmallBusiness = {
            ...KOR,
            books: {
                from: "2026-12-01",
                entered: [
                    {
                        year: 2026,
                        part: "year",
                        amount: "15000.00",
                        entered_at: "2026-12-10T10:00:00Z",
                    },
                ],
            },
        };
        answer(status);
        render(<SmallBusinessPanel />);
        await screen.findByTestId("small-business-turnover");
        fireEvent.click(screen.getByRole("checkbox"));
        fireEvent.change(screen.getByLabelText("Kezdőnap"), {
            target: { value: "2027-04-01" },
        });
        const field = screen.getByLabelText("Árbevétel 2026");
        // The last figure stays unless the owner types another.
        expect(field).toHaveAttribute("placeholder", "15000.00");
        answer({ ...status, enabled: true, start_date: "2027-04-01" });
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: true,
                        start_date: "2027-04-01",
                        end_date: null,
                        previous_year_turnover: "15000.00",
                        before_books_turnover: null,
                        limit_crossed: false,
                    },
                },
            }),
        );
        fireEvent.change(await screen.findByLabelText("Árbevétel 2026"), {
            target: { value: "16000" },
        });
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: true,
                        start_date: "2027-04-01",
                        end_date: null,
                        previous_year_turnover: "16000",
                        before_books_turnover: null,
                        limit_crossed: false,
                    },
                },
            }),
        );
    });

    it("knows which previous year to ask", () => {
        expect(previousYearToAsk("2027-04-01", { from: "2026-01-01" })).toBe(
            null,
        );
        expect(previousYearToAsk("2027-04-01", { from: "2026-01-02" })).toBe(
            2026,
        );
        expect(previousYearToAsk("2027-04-01", null)).toBe(2026);
        expect(previousYearToAsk("", null)).toBe(null);
    });

    it("asks the turnover before the books when they start after 1 January", async () => {
        answer({ ...KOR, books: { from: "2027-03-01", entered: [] } });
        render(<SmallBusinessPanel />);
        await screen.findByTestId("small-business-turnover");
        fireEvent.click(screen.getByRole("checkbox"));
        fireEvent.change(screen.getByLabelText("Kezdőnap"), {
            target: { value: "2027-04-01" },
        });
        fireEvent.change(
            screen.getByLabelText(
                "Árbevétel 2027 a könyvelés kezdete előtt (2027-03-01)",
            ),
            { target: { value: "9000" } },
        );
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: true,
                        start_date: "2027-04-01",
                        end_date: null,
                        previous_year_turnover: null,
                        before_books_turnover: "9000",
                        limit_crossed: false,
                    },
                },
            }),
        );
        expect(beforeBooksYearToAsk("2027-04-01", { from: "2027-01-01" })).toBe(
            null,
        );
        expect(beforeBooksYearToAsk("2027-04-01", null)).toBe(2027);
    });

    it("ends at once when the limit is crossed", async () => {
        answer({ ...KOR, enabled: true, start_date: "2027-01-01" });
        render(<SmallBusinessPanel />);
        await screen.findByTestId("small-business-turnover");
        fireEvent.click(screen.getAllByRole("checkbox")[0]);
        fireEvent.change(screen.getByLabelText("A mentesség utolsó napja"), {
            target: { value: "2027-05-20" },
        });
        fireEvent.click(
            screen.getByLabelText(
                "A határ átlépve: a mentesség azonnal megszűnik",
            ),
        );
        fireEvent.click(screen.getByRole("button"));
        await waitFor(() =>
            expect(mocks.dispatch).toHaveBeenCalledWith({
                kind: "save",
                payload: {
                    setting: {
                        enabled: false,
                        start_date: "2027-01-01",
                        end_date: "2027-05-20",
                        previous_year_turnover: null,
                        before_books_turnover: null,
                        limit_crossed: true,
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
