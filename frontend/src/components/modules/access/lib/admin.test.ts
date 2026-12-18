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
import { nextPage } from "@/components/modules/auth/lib/next_page";
import {
    ROLES,
    actor,
    member,
} from "@/components/modules/access/admin/admin_fixtures";
import {
    catalogue,
    changeRefusal,
    describeDetail,
    holdsRoles,
    invitationToken,
    isLastAdmin,
    moduleLabel,
    permissionLabel,
    removalRefusal,
    roleLabel,
    transitionalMembers,
} from "./admin";
import { MODULES } from "./permissions";

const nl = i18n.getFixedT("nl");
const role = (id: string) => ROLES.filter((r) => r.id === id);

describe("the labels", () => {
    it("are words, not keys, in every language", () => {
        expect(permissionLabel(nl, "sales_invoices:post")).toBe(
            "Verkoopfacturen: definitief maken",
        );
        expect(roleLabel(nl, ROLES[0])).toBe("Bedrijfsbeheerder");
        expect(roleLabel(nl, ROLES[4])).toBe("Kassa");
        for (const language of ["hu", "en", "nl", "fr"]) {
            const t = i18n.getFixedT(language);
            for (const module of MODULES) {
                const label = moduleLabel(t, module);
                expect(label, `${language} ${module}`).not.toContain("access.");
                expect(label).not.toBe(module === "peppol" ? "" : module);
            }
        }
    });
});

describe("the catalogue grid", () => {
    it("is read from the role with every permission", () => {
        const grid = catalogue(ROLES);
        expect(grid.map((row) => row.module)).toEqual([
            "users",
            "audit_log",
            "contacts",
            "sales_invoices",
            "vat_returns",
        ]);
        expect(grid[0].actions).toEqual(["view", "administer"]);
    });
});

describe("the guards", () => {
    const admin = member("admin", ["r-admin"]);
    const bookkeeper = member("bk", ["r-boekhouder"]);
    const manager = actor([
        "users:view",
        "users:administer",
        "contacts:view",
        "vat_returns:view",
    ]);

    it("give a role only with all its permissions", () => {
        expect(holdsRoles(manager, role("r-boekhouder"))).toBe(true);
        expect(holdsRoles(manager, role("r-verkoper"))).toBe(false);
        // A role with all permissions only by who holds all.
        expect(holdsRoles(actor(ALL()), role("r-admin"))).toBe(false);
        expect(holdsRoles(actor("all"), role("r-admin"))).toBe(true);
    });

    it("refuse the own member, and members with more permissions", () => {
        expect(changeRefusal(manager, "bk", bookkeeper, ROLES)).toBe("self");
        expect(changeRefusal(manager, "me", admin, ROLES)).toBe("escalation");
        expect(changeRefusal(manager, "me", bookkeeper, ROLES)).toBeNull();
    });

    it("keep the last active administrator", () => {
        const other = member("other", ["r-admin"]);
        expect(isLastAdmin(admin, [admin, bookkeeper])).toBe(true);
        expect(isLastAdmin(admin, [admin, other])).toBe(false);
        const suspended = member("other", ["r-admin"], "suspended");
        expect(isLastAdmin(admin, [admin, suspended])).toBe(true);
        expect(removalRefusal(actor("all"), "me", admin, [admin], ROLES)).toBe(
            "last_admin",
        );
        expect(
            removalRefusal(actor("all"), "me", admin, [admin, other], ROLES),
        ).toBeNull();
    });

    it("find the members with the transitional role", () => {
        const lid = member("lid", ["r-lid"]);
        expect(transitionalMembers([admin, lid])).toEqual([lid]);
    });
});

function ALL(): string[] {
    return ROLES[0].permissions;
}

describe("the audit detail", () => {
    const entry = (detail: unknown) => ({
        id: "e",
        at: "2026-12-18T10:00:00Z",
        actor_kind: "user",
        event: "denied",
        detail,
    });

    it("says how an account joined", () => {
        expect(describeDetail(nl, entry({ account: "taken_over" }))).toBe(
            "Niet-bevestigd account overgenomen via de uitnodiging",
        );
        expect(describeDetail(nl, entry({ account: "existing" }))).toBe("");
    });

    it("names the refused permission and the changed ones", () => {
        expect(
            describeDetail(
                nl,
                entry({
                    permission: "vat_returns:close",
                    method: "POST",
                    route: "/api/vat_returns/close",
                }),
            ),
        ).toBe("Btw-aangiften: afsluiten (POST /api/vat_returns/close)");
        expect(
            describeDetail(
                nl,
                entry({
                    added: ["contacts:view"],
                    removed: ["sales_invoices:post"],
                }),
            ),
        ).toBe(
            "+ Klanten en leveranciers: bekijken; - Verkoopfacturen: definitief maken",
        );
    });
});

describe("the invitation link", () => {
    it("reads the token from the fragment", () => {
        expect(invitationToken("#abc_123")).toBe("abc_123");
        expect(invitationToken("")).toBe("");
    });

    it("lets the login return only to a page of the app", () => {
        const dashboard = { path: "/vezerlopult", state: null };
        expect(
            nextPage({ next: "/meghivas", nextState: { token: "abc" } }),
        ).toEqual({ path: "/meghivas", state: { token: "abc" } });
        expect(nextPage({ next: "//evil.example.com" })).toEqual(dashboard);
        expect(nextPage({ next: "/\\evil.example.com" })).toEqual(dashboard);
        expect(nextPage({ next: "https://evil.example.com" })).toEqual(
            dashboard,
        );
        expect(nextPage(null)).toEqual(dashboard);
    });
});
