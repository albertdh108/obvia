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

import { describe, expect, it } from "vitest";
import type { Approval, Policy } from "./api";
import {
    canDecide,
    filterOf,
    operationName,
    reasonKey,
    statusKey,
    summaryLines,
} from "./helpers";
import { policyInput } from "./policy";

const APPROVAL: Approval = {
    id: "a1",
    integration_id: "i1",
    integration_name: "Shop",
    key_id: "k1",
    channel: "api",
    operation: "POST /invoices/finalize",
    summary: {},
    body: '{"id":"x"}',
    body_sha256: "00",
    idempotency_key: null,
    reason: "policy",
    status: "pending",
    requested_at: "2026-12-26T10:00:00Z",
    expires_at: "2027-01-02T10:00:00Z",
    decision_note: "",
};

describe("approvals helpers", () => {
    it("reads the tab of the list, pending by default", () => {
        expect(filterOf(null)).toBe("pending");
        expect(filterOf("expired")).toBe("expired");
        expect(filterOf("nonsense")).toBe("pending");
    });

    it("names a status and a reason, a new one as unknown", () => {
        expect(statusKey("executed")).toBe("approvals.status.executed");
        expect(statusKey("something_new")).toBe("approvals.status.unknown");
        expect(reasonKey("amount")).toBe("approvals.reason.amount");
        expect(reasonKey("x")).toBe("approvals.reason.policy");
    });

    it("names an operation by its path", () => {
        expect(operationName("POST /invoices/finalize")).toBe(
            "invoices_finalize",
        );
        expect(operationName("PUT /customers/update")).toBe("customers_update");
    });

    it("shows the summary in a fixed order, without what is missing", () => {
        expect(
            summaryLines({
                amount_net: "100.00",
                operation: "POST /invoices/finalize",
                contact: "Klant BV",
                document: "invoice",
                number: null,
                send_peppol: true,
            }),
        ).toEqual([
            { field: "document", value: "invoice" },
            { field: "contact", value: "Klant BV" },
            { field: "amount_net", value: "100.00" },
            { field: "send_peppol", value: "true" },
        ]);
    });

    it("lets a person decide only while pending and not expired", () => {
        const now = new Date("2026-12-27T00:00:00Z");
        expect(canDecide(APPROVAL, now)).toBe(true);
        expect(canDecide({ ...APPROVAL, status: "executed" }, now)).toBe(false);
        expect(canDecide(APPROVAL, new Date("2027-01-03T00:00:00Z"))).toBe(
            false,
        );
    });

    it("sends the policy as the server takes it", () => {
        const policy: Policy = {
            expiry_days: 7,
            operations: [
                {
                    operation: "POST /invoices/finalize",
                    permission: "sales_invoices:post",
                    required: true,
                    default_required: true,
                    has_amount: true,
                    min_amount: " 1000,50 ",
                },
                {
                    operation: "POST /customers/create",
                    permission: "contacts:create",
                    required: false,
                    default_required: false,
                    has_amount: false,
                    min_amount: null,
                },
                {
                    operation: "POST /quotes/issue",
                    permission: "quotes:post",
                    required: false,
                    default_required: false,
                    has_amount: true,
                    min_amount: "50",
                },
            ],
            integrations: [
                {
                    integration_id: "i1",
                    integration_name: "Shop",
                    active: true,
                    mode: "always",
                },
            ],
        };
        expect(policyInput(policy)).toEqual({
            expiry_days: 7,
            operations: [
                {
                    operation: "POST /invoices/finalize",
                    required: true,
                    min_amount: "1000.50",
                },
                {
                    operation: "POST /customers/create",
                    required: false,
                    min_amount: null,
                },
                {
                    operation: "POST /quotes/issue",
                    required: false,
                    min_amount: null,
                },
            ],
            integrations: [{ integration_id: "i1", mode: "always" }],
        });
    });
});
