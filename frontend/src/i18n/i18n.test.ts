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

import { afterEach, describe, expect, it, vi } from "vitest";
import i18n, {
    currentLocale,
    DEFAULT_LANGUAGE,
    LANGUAGES,
    LANGUAGE_STORAGE_KEY,
    detectLanguage,
    isLanguageCode,
    setLanguage,
    TRANSLATIONS,
} from "@/i18n";
import { formatDateLocal } from "@/lib/utils";
import { countryName, currencyName } from "./names";

type Tree = { [key: string]: string | Tree };

function flatten(tree: Tree, prefix = ""): Map<string, string> {
    const result = new Map<string, string>();
    for (const [key, value] of Object.entries(tree)) {
        const path = prefix ? `${prefix}.${key}` : key;
        if (typeof value === "string") {
            result.set(path, value);
        } else {
            for (const [subPath, text] of flatten(value, path)) {
                result.set(subPath, text);
            }
        }
    }
    return result;
}

function placeholders(text: string): string[] {
    return [...text.matchAll(/\{\{\s*(\w+)\s*\}\}/g)]
        .map((match) => match[1])
        .sort();
}

// The tests build with every module (vitest.config.ts), so these are the
// language files with the sections of every module.
const translations: Record<string, Tree> = TRANSLATIONS;
const source = flatten(TRANSLATIONS.hu);

describe("language files", () => {
    it("cover every offered language", () => {
        expect(Object.keys(translations).sort()).toEqual(
            LANGUAGES.map((language) => language.code).sort(),
        );
    });

    for (const [code, translation] of Object.entries(translations)) {
        const texts = flatten(translation);

        it(`${code}: has exactly the Hungarian keys`, () => {
            expect([...texts.keys()].sort()).toEqual([...source.keys()].sort());
        });

        it(`${code}: has no empty texts`, () => {
            const empty = [...texts].filter(([, text]) => text.trim() === "");
            expect(empty).toEqual([]);
        });

        it(`${code}: keeps the placeholders of each Hungarian text`, () => {
            for (const [key, text] of source) {
                expect(placeholders(texts.get(key) ?? ""), key).toEqual(
                    placeholders(text),
                );
            }
        });
    }
});

describe("detectLanguage", () => {
    afterEach(() => {
        localStorage.removeItem(LANGUAGE_STORAGE_KEY);
        vi.restoreAllMocks();
    });

    it("uses the saved choice first", () => {
        localStorage.setItem(LANGUAGE_STORAGE_KEY, "fr");
        vi.spyOn(navigator, "languages", "get").mockReturnValue(["nl-BE"]);
        expect(detectLanguage()).toBe("fr");
    });

    it("ignores a saved value that is not offered", () => {
        localStorage.setItem(LANGUAGE_STORAGE_KEY, "xx");
        vi.spyOn(navigator, "languages", "get").mockReturnValue(["nl-BE"]);
        expect(detectLanguage()).toBe("nl");
    });

    it("takes the first offered browser language", () => {
        vi.spyOn(navigator, "languages", "get").mockReturnValue([
            "de-DE",
            "fr-BE",
            "nl-BE",
        ]);
        expect(detectLanguage()).toBe("fr");
    });

    it("falls back to Hungarian", () => {
        vi.spyOn(navigator, "languages", "get").mockReturnValue(["de-DE"]);
        expect(detectLanguage()).toBe(DEFAULT_LANGUAGE);
    });
});

describe("setLanguage", () => {
    afterEach(async () => {
        localStorage.removeItem(LANGUAGE_STORAGE_KEY);
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("switches the texts, remembers the choice and sets the page language", async () => {
        await setLanguage("nl");
        expect(i18n.t("nav.customers")).toBe("Klanten");
        expect(localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe("nl");
        expect(document.documentElement.lang).toBe("nl");
    });

    it("formats dates in the chosen language", async () => {
        await setLanguage("nl");
        expect(currentLocale()).toBe("nl-BE");
        expect(formatDateLocal("2026-11-29T10:05:00Z", "Europe/Brussels")).toBe(
            new Date("2026-11-29T10:05:00Z").toLocaleString("nl-BE", {
                timeZone: "Europe/Brussels",
            }),
        );
        await setLanguage("hu");
        expect(currentLocale()).toBe("hu-HU");
    });

    it("fills in placeholders", async () => {
        await setLanguage("en");
        expect(i18n.t("errors.request_failed", { status: 418 })).toBe(
            "The request failed (418).",
        );
    });
});

describe("country and currency names", () => {
    afterEach(async () => {
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("keeps the server's Hungarian names in Hungarian", () => {
        expect(countryName("HU", "Magyarország")).toBe("Magyarország");
        expect(currencyName("HUF", "Forint")).toBe("Forint");
    });

    it("uses the browser's names in other languages", async () => {
        await i18n.changeLanguage("nl");
        expect(countryName("BE", "Belgium")).toBe("België");
        expect(countryName("HU", "Magyarország")).toBe("Hongarije");
        await i18n.changeLanguage("fr");
        expect(countryName("BE", "Belgium")).toBe("Belgique");
    });

    it("falls back to the server name for an unknown code", async () => {
        await i18n.changeLanguage("nl");
        expect(countryName("not a code", "Valami")).toBe("Valami");
    });
});

describe("isLanguageCode", () => {
    it("accepts only offered languages", () => {
        expect(isLanguageCode("nl")).toBe(true);
        expect(isLanguageCode("de")).toBe(false);
        expect(isLanguageCode(null)).toBe(false);
    });
});
