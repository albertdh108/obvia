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
import i18n from "@/i18n";
import { availableCents, batchActions, sepaBlock } from "./helpers";
import type { Payable } from "./schemas";

const t = i18n.getFixedT("nl");

const batch = {
    status: "draft",
    approval_required: true,
    created_by_id: "u1",
    submitted_by_id: null,
};

describe("batchActions", () => {
    it("a draft with approval is submitted, not validated", () => {
        const a = batchActions(batch, "u1");
        expect(a.submit).toBe(true);
        expect(a.validate).toBe(false);
        expect(a.edit).toBe(true);
        expect(a.download).toBe(false);
    });

    it("a draft without approval is validated directly", () => {
        const a = batchActions({ ...batch, approval_required: false }, "u1");
        expect(a.submit).toBe(false);
        expect(a.validate).toBe(true);
    });

    it("the preparer cannot approve, another user can", () => {
        const waiting = {
            ...batch,
            status: "to_approve",
            submitted_by_id: "u2",
        };
        expect(batchActions(waiting, "u1").approve).toBe(false);
        expect(batchActions(waiting, "u1").approveOwn).toBe(true);
        expect(batchActions(waiting, "u2").approve).toBe(false);
        expect(batchActions(waiting, "u3").approve).toBe(true);
    });

    it("a validated batch is closed: file and reconciliation only", () => {
        const a = batchActions({ ...batch, status: "validated" }, "u3");
        expect(a).toEqual({
            edit: false,
            submit: false,
            approve: false,
            approveOwn: false,
            validate: false,
            cancel: false,
            download: true,
            reconcile: true,
        });
        expect(
            batchActions({ ...batch, status: "reconciled" }, "u3").reconcile,
        ).toBe(false);
    });
});

describe("payables", () => {
    const row = (available: string, iban: string | null, trusted: boolean) =>
        ({ available, iban, iban_trusted: trusted }) as Payable;

    it("credit notes reduce the sum", () => {
        expect(
            availableCents([
                row("49.00", null, false),
                row("-10.50", null, false),
            ]),
        ).toBe(3850);
    });

    it("SEPA needs a trusted IBAN", () => {
        expect(sepaBlock(t, row("1", null, false))).toBe(t("payments.no_iban"));
        expect(sepaBlock(t, row("1", "BE68539007547034", false))).toBe(
            t("payments.untrusted"),
        );
        expect(sepaBlock(t, row("1", "BE68539007547034", true))).toBeNull();
    });
});
