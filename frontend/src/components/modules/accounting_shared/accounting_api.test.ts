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

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as accounts from "@/components/modules/accounts/lib/service";
import * as fiscalYears from "@/components/modules/fiscal_years/lib/service";
import * as journals from "@/components/modules/journals/lib/service";
import * as entries from "@/components/modules/journal_entries/lib/service";
import * as reports from "@/components/modules/accounting_reports/lib/service";

function json(body: unknown, status = 200) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

const account = {
    id: "acc-1",
    code: "400000",
    name: "Handelsdebiteuren",
    allows_posting: true,
    is_active: true,
    created_by_id: "user-1",
    created_by: "Test User",
    created_at: "2027-01-01T10:00:00Z",
    updated_at: "2027-01-01T10:00:00Z",
};
const fiscalYear = {
    id: "fy-1",
    name: "2027",
    start_date: "2027-01-01",
    end_date: "2027-12-31",
    status: "open",
    closed_at: null,
    closed_by: null,
    created_by: "Test User",
    created_at: "2027-01-01T10:00:00Z",
    updated_at: "2027-01-01T10:00:00Z",
};
const journal = {
    id: "jr-1",
    code: "VER",
    name: "Verkopen",
    journal_type: "sale",
    account_id: null,
    account_code: null,
    account_name: null,
    is_active: true,
    created_by: "Test User",
    created_at: "2027-01-01T10:00:00Z",
    updated_at: "2027-01-01T10:00:00Z",
};
const entry = {
    id: "en-1",
    journal_id: "jr-1",
    journal_code: "VER",
    journal_name: "Verkopen",
    fiscal_year_id: "fy-1",
    fiscal_year_name: "2027",
    number: 1,
    display_number: "VER/2027/00001",
    entry_date: "2027-01-15",
    description: "Invoice 2027-001",
    status: "posted",
    reversal_of_id: null,
    reversed_by_id: null,
    posted_at: "2027-01-15T10:00:00Z",
    posted_by: "Test User",
    created_by: "Test User",
    created_at: "2027-01-15T10:00:00Z",
    updated_at: "2027-01-15T10:00:00Z",
    total_debit: "121.00",
    total_credit: "121.00",
    lines: [
        {
            id: "line-1",
            line_no: 1,
            account_id: "acc-1",
            account_code: "400000",
            account_name: "Handelsdebiteuren",
            description: "",
            debit: "121.00",
            credit: "0.00",
            customer_id: null,
            customer_name: null,
        },
    ],
};
const entryInput = {
    id: null,
    journal_id: "jr-1",
    entry_date: "2027-01-15",
    description: "Invoice 2027-001",
    lines: [
        {
            account_id: "acc-1",
            description: "",
            debit: "121.00",
            credit: "0.00",
            customer_id: null,
        },
        {
            account_id: "acc-2",
            description: "",
            debit: "0.00",
            credit: "121.00",
            customer_id: null,
        },
    ],
};

describe("accounting API", () => {
    const fetchMock = vi.fn<typeof fetch>();

    beforeEach(() => {
        fetchMock.mockReset();
        fetchMock.mockResolvedValue(json({ data: null }));
        vi.stubGlobal("fetch", fetchMock);
    });
    afterEach(() => vi.unstubAllGlobals());

    it.each([
        [
            "account get",
            () => accounts.get("acc-1", "token"),
            "/api/accounts/get?uuid=acc-1",
            "GET",
        ],
        [
            "account list",
            () => accounts.list("q1", "token"),
            "/api/accounts/list?q=q1",
            "GET",
        ],
        [
            "account create",
            () => accounts.save({ ...account, id: null }, "token"),
            "/api/accounts/create",
            "POST",
        ],
        [
            "account update",
            () => accounts.save(account, "token"),
            "/api/accounts/update",
            "PUT",
        ],
        [
            "account delete",
            () => accounts.deleteItem("acc-1", "token"),
            "/api/accounts/delete?uuid=acc-1",
            "DELETE",
        ],
        [
            "account options",
            () => accounts.select_list("token"),
            "/api/accounts/select_list",
            "GET",
        ],
        [
            "template",
            () => accounts.load_template("be_mar", "token"),
            "/api/accounts/load_template",
            "POST",
        ],
        [
            "fiscal year list",
            () => fiscalYears.list(null, "token"),
            "/api/fiscal_years/list",
            "GET",
        ],
        [
            "fiscal year create",
            () => fiscalYears.save({ ...fiscalYear, id: null }, "token"),
            "/api/fiscal_years/create",
            "POST",
        ],
        [
            "fiscal year close",
            () => fiscalYears.close("fy-1", "token"),
            "/api/fiscal_years/close",
            "POST",
        ],
        [
            "fiscal year options",
            () => fiscalYears.select_list("token"),
            "/api/fiscal_years/select_list",
            "GET",
        ],
        [
            "journal update",
            () => journals.save(journal, "token"),
            "/api/journals/update",
            "PUT",
        ],
        [
            "standard journals",
            () => journals.create_defaults("token"),
            "/api/journals/create_defaults",
            "POST",
        ],
        [
            "journal options",
            () => journals.select_list("token"),
            "/api/journals/select_list",
            "GET",
        ],
        [
            "entry get",
            () => entries.get("en-1", "token"),
            "/api/journal_entries/get?uuid=en-1",
            "GET",
        ],
        [
            "entry create",
            () => entries.save(entryInput, "token"),
            "/api/journal_entries/create",
            "POST",
        ],
        [
            "entry update",
            () => entries.save({ ...entryInput, id: "en-1" }, "token"),
            "/api/journal_entries/update",
            "PUT",
        ],
        [
            "entry delete",
            () => entries.deleteItem("en-1", "token"),
            "/api/journal_entries/delete?uuid=en-1",
            "DELETE",
        ],
        [
            "entry post",
            () => entries.post("en-1", "2027-01-15T10:00:00Z", "token"),
            "/api/journal_entries/post",
            "POST",
        ],
        [
            "entry reverse",
            () => entries.reverse("en-1", "2027-02-01", "token"),
            "/api/journal_entries/reverse",
            "POST",
        ],
        [
            "trial balance",
            () => reports.trial_balance("fy-1", "2027-06-30", "token"),
            "/api/accounting_reports/trial_balance?fiscal_year_id=fy-1&date_to=2027-06-30",
            "GET",
        ],
        [
            "trial balance without end date",
            () => reports.trial_balance("fy-1", null, "token"),
            "/api/accounting_reports/trial_balance?fiscal_year_id=fy-1",
            "GET",
        ],
        [
            "general ledger",
            () => reports.general_ledger("acc-1", "fy-1", "token"),
            "/api/accounting_reports/general_ledger?account_id=acc-1&fiscal_year_id=fy-1",
            "GET",
        ],
    ])("sends %s to the right address", async (_name, invoke, url, method) => {
        await invoke();
        const [actualUrl, options] = fetchMock.mock.calls[0];
        expect(actualUrl).toBe(url);
        expect(options?.method).toBe(method);
        expect(options?.headers).toMatchObject({
            Authorization: "Bearer token",
        });
    });

    it("sends the bodies of the contract", async () => {
        await entries.save(entryInput, null);
        expect(JSON.parse(fetchMock.mock.calls[0][1]?.body as string)).toEqual(
            entryInput,
        );
        await entries.reverse("en-1", "2027-02-01", null);
        expect(JSON.parse(fetchMock.mock.calls[1][1]?.body as string)).toEqual({
            id: "en-1",
            entry_date: "2027-02-01",
        });
        await fiscalYears.close("fy-1", null);
        expect(JSON.parse(fetchMock.mock.calls[2][1]?.body as string)).toEqual({
            id: "fy-1",
        });
        await entries.post("en-1", "2027-01-15T10:00:00Z", null);
        expect(JSON.parse(fetchMock.mock.calls[3][1]?.body as string)).toEqual({
            id: "en-1",
            updated_at: "2027-01-15T10:00:00Z",
        });
        await accounts.load_template("be_mar", null);
        expect(JSON.parse(fetchMock.mock.calls[4][1]?.body as string)).toEqual({
            template: "be_mar",
        });
    });

    it("accepts the responses described in the design", async () => {
        const cases: [() => Promise<{ kind: string }>, unknown][] = [
            [() => accounts.get("acc-1", null), { data: account }],
            [
                () => accounts.list(null, null),
                { data: [account], meta: { page: 1, limit: 25, total: 1 } },
            ],
            [
                () => accounts.load_template("be_mar", null),
                { data: { added: 120 } },
            ],
            [() => fiscalYears.get("fy-1", null), { data: fiscalYear }],
            [() => journals.get("jr-1", null), { data: journal }],
            [() => entries.get("en-1", null), { data: entry }],
            [
                () => entries.list(null, null),
                {
                    data: [{ ...entry, lines: undefined }],
                    meta: { page: 1, limit: 25, total: 1 },
                },
            ],
            [() => entries.save(entryInput, null), { data: entry }],
            [
                () => entries.post("en-1", "2027-01-15T10:00:00Z", null),
                { data: entry },
            ],
            [
                () => accounts.select_list(null),
                {
                    data: [
                        { value: "acc-1", title: "400000 Handelsdebiteuren" },
                    ],
                },
            ],
            [
                () => reports.trial_balance("fy-1", null, null),
                {
                    data: [
                        {
                            account_id: "acc-1",
                            account_code: "400000",
                            account_name: "Handelsdebiteuren",
                            debit: "121.00",
                            credit: "0.00",
                            balance_debit: "121.00",
                            balance_credit: "0.00",
                        },
                    ],
                },
            ],
        ];
        for (const [invoke, body] of cases) {
            fetchMock.mockResolvedValueOnce(json(body));
            expect((await invoke()).kind).toBe("success");
        }
    });

    it("passes on field and line errors of an entry", async () => {
        const fields = {
            journal_id: null,
            entry_date: null,
            description: null,
            lines: "Not balanced",
            line_errors: [
                null,
                {
                    account_id: "Inactive account",
                    debit: null,
                    credit: null,
                    description: null,
                },
            ],
        };
        fetchMock.mockResolvedValueOnce(
            json({ error: { message: "Invalid", fields } }, 422),
        );
        expect(await entries.save(entryInput, null)).toEqual({
            kind: "http_error",
            status: 422,
            body: { error: { message: "Invalid", fields } },
        });
    });
});
