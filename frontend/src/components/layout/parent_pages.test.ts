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
import { parentPages } from "./parent_pages";

const t = i18n.t.bind(i18n);

describe("parentPages", () => {
    it("leads from a record back to its list and the dashboard", () => {
        expect(parentPages("/vevo/reszletek/123", true, t)).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
            { label: "Vevő lista", to: "/vevo/lista" },
        ]);
        expect(
            parentPages("/raktarkeszlet-mozgas/letrehozas", true, t),
        ).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
            { label: "Készletmozgás lista", to: "/raktarkeszlet-mozgas/lista" },
        ]);
    });

    it("leads a contact made from the supplier list back to it", () => {
        expect(
            parentPages("/vevo/letrehozas", true, t, "?role=supplier"),
        ).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
            { label: "Beszállítók", to: "/beszallito/lista" },
        ]);
    });

    it("leads from an accounting record back to its list", () => {
        expect(parentPages("/konyveles/reszletek/1", true, t)).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
            { label: "Könyvelési tételek", to: "/konyveles/lista" },
        ]);
        expect(parentPages("/fokonyvi-karton", true, t)).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
            { label: "Főkönyvi kivonat", to: "/fokonyvi-kivonat" },
        ]);
    });

    it("leads from a list back to the dashboard", () => {
        expect(parentPages("/adatbazis/lista", true, t)).toEqual([
            { label: "Vezérlőpult", to: "/vezerlopult" },
        ]);
    });

    it("has nothing above the dashboard or the home page", () => {
        expect(parentPages("/vezerlopult", true, t)).toEqual([]);
        expect(parentPages("/", false, t)).toEqual([]);
    });

    it("leads to the home page when logged out", () => {
        expect(parentPages("/bejelentkezes", false, t)).toEqual([
            { label: "Kezdőoldal", to: "/" },
        ]);
    });
});
