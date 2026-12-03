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

import React, { useCallback, useEffect } from "react";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { SelectOptionList } from "@/lib/interface";
import { useAppDispatch } from "@/store/hooks.ts";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectCustomers } from "@/components/modules/customers/lib/slice";
import {
    getSettings,
    listTaxes,
    selectProducts,
    selectServices,
} from "./lib/slice";
import type { DocumentTax, InvoicingSettings } from "./lib/schemas";
import { taxTitle } from "./document_helpers";

export interface DocumentOptions {
    customers: SelectOptionList;
    products: SelectOptionList;
    services: SelectOptionList;
    /** Active VAT rates. */
    taxes: DocumentTax[];
    settings: InvoicingSettings | null;
}

/** Everything a quote or invoice form chooses from. */
export function useDocumentOptions(): DocumentOptions {
    const dispatch = useAppDispatch();
    const customers = useSelectOptions(
        useCallback(() => dispatch(selectCustomers({})).unwrap(), [dispatch]),
    );
    const products = useSelectOptions(
        useCallback(() => dispatch(selectProducts({})).unwrap(), [dispatch]),
    );
    const services = useSelectOptions(
        useCallback(() => dispatch(selectServices({})).unwrap(), [dispatch]),
    );
    const [taxes, setTaxes] = React.useState<DocumentTax[]>([]);
    const [settings, setSettings] = React.useState<InvoicingSettings | null>(
        null,
    );
    useEffect(() => {
        let active = true;
        dispatch(listTaxes({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active)
                            setTaxes(
                                (data ?? []).filter(
                                    (tax) => tax.status === "active",
                                ),
                            );
                    },
                }),
            )
            .catch(() => undefined);
        dispatch(getSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active) setSettings(data);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);
    return { customers, products, services, taxes, settings };
}

/** The list plus the extra options whose value is not in it. */
export function withMissing(
    list: SelectOptionList,
    extra: SelectOptionList,
): SelectOptionList {
    const present = new Set(list.map((option) => option.value));
    const missing = extra.filter((option) => {
        if (option.value === "" || present.has(option.value)) return false;
        present.add(option.value);
        return true;
    });
    return missing.length === 0 ? list : [...list, ...missing];
}

/** The active VAT rates as options, e.g. for a product's default rate. */
export function useTaxOptions(): SelectOptionList {
    const dispatch = useAppDispatch();
    const [options, setOptions] = React.useState<SelectOptionList>([]);
    useEffect(() => {
        let active = true;
        dispatch(listTaxes({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (active)
                            setOptions(
                                (data ?? [])
                                    .filter((tax) => tax.status === "active")
                                    .map((tax) => ({
                                        value: tax.id,
                                        title: taxTitle(tax),
                                    })),
                            );
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);
    return options;
}
