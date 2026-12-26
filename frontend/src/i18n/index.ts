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

import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { en } from "./locales/en";
import { fr } from "./locales/fr";
import { hu } from "./locales/hu";
import { nl } from "./locales/nl";
import { approvalsEn } from "./locales/approvals/en";
import { approvalsFr } from "./locales/approvals/fr";
import { approvalsHu } from "./locales/approvals/hu";
import { approvalsNl } from "./locales/approvals/nl";
import { purchaseOrdersEn } from "./locales/purchase_orders/en";
import { purchaseOrdersFr } from "./locales/purchase_orders/fr";
import { purchaseOrdersHu } from "./locales/purchase_orders/hu";
import { purchaseOrdersNl } from "./locales/purchase_orders/nl";

/** Languages the interface offers, each named in its own language. */
export const LANGUAGES = [
    { code: "hu", label: "Magyar" },
    { code: "en", label: "English" },
    { code: "nl", label: "Nederlands" },
    { code: "fr", label: "Français" },
] as const;

export type LanguageCode = (typeof LANGUAGES)[number]["code"];

/** Locale used for dates and numbers in each interface language. */
const LOCALES: Record<LanguageCode, string> = {
    hu: "hu-HU",
    en: "en-GB",
    nl: "nl-BE",
    fr: "fr-BE",
};

export const DEFAULT_LANGUAGE: LanguageCode = "hu";

export const LANGUAGE_STORAGE_KEY = "obvia.language";

export function isLanguageCode(value: unknown): value is LanguageCode {
    return LANGUAGES.some((language) => language.code === value);
}

function readStoredLanguage(): string | null {
    try {
        return localStorage.getItem(LANGUAGE_STORAGE_KEY);
    } catch {
        return null;
    }
}

/**
 * The language to start with: the user's earlier choice, otherwise the first
 * supported browser language, otherwise Hungarian.
 */
export function detectLanguage(): LanguageCode {
    const stored = readStoredLanguage();
    if (isLanguageCode(stored)) {
        return stored;
    }
    const browserLanguages =
        typeof navigator === "undefined"
            ? []
            : (navigator.languages ?? [navigator.language]);
    for (const tag of browserLanguages) {
        const base = tag?.split("-")[0]?.toLowerCase();
        if (isLanguageCode(base)) {
            return base;
        }
    }
    return DEFAULT_LANGUAGE;
}

/** The locale for formatting dates and numbers in the current language. */
export function currentLocale(): string {
    const language = i18n.resolvedLanguage ?? i18n.language;
    return LOCALES[isLanguageCode(language) ? language : DEFAULT_LANGUAGE];
}

/** Switches the interface language and remembers the choice. */
export async function setLanguage(code: LanguageCode): Promise<void> {
    try {
        localStorage.setItem(LANGUAGE_STORAGE_KEY, code);
    } catch {
        // Storage may be unavailable (private mode); the switch still works.
    }
    await i18n.changeLanguage(code);
}

i18n.on("languageChanged", (language) => {
    if (typeof document !== "undefined") {
        document.documentElement.lang = language;
    }
});

/**
 * The texts of each language: the language file and the sections of the
 * modules in this build. A build without purchase orders or approvals
 * (`OBVIA_FEATURES`, docs/build-profiles.md) leaves their texts out.
 */
export const TRANSLATIONS = {
    hu: {
        ...hu,
        ...(__OBVIA_PURCHASE_ORDERS__ && { purchase_orders: purchaseOrdersHu }),
        ...(__OBVIA_APPROVALS__ && { approvals: approvalsHu }),
    },
    en: {
        ...en,
        ...(__OBVIA_PURCHASE_ORDERS__ && { purchase_orders: purchaseOrdersEn }),
        ...(__OBVIA_APPROVALS__ && { approvals: approvalsEn }),
    },
    nl: {
        ...nl,
        ...(__OBVIA_PURCHASE_ORDERS__ && { purchase_orders: purchaseOrdersNl }),
        ...(__OBVIA_APPROVALS__ && { approvals: approvalsNl }),
    },
    fr: {
        ...fr,
        ...(__OBVIA_PURCHASE_ORDERS__ && { purchase_orders: purchaseOrdersFr }),
        ...(__OBVIA_APPROVALS__ && { approvals: approvalsFr }),
    },
};

void i18n.use(initReactI18next).init({
    resources: {
        hu: { translation: TRANSLATIONS.hu },
        en: { translation: TRANSLATIONS.en },
        nl: { translation: TRANSLATIONS.nl },
        fr: { translation: TRANSLATIONS.fr },
    },
    lng: detectLanguage(),
    fallbackLng: DEFAULT_LANGUAGE,
    supportedLngs: LANGUAGES.map((language) => language.code),
    interpolation: { escapeValue: false },
    initAsync: false,
});

export default i18n;
