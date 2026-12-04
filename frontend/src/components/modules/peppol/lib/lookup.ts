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

import type { AppDispatch } from "@/store";
import type { CustomerPeppol } from "./schemas";
import { peppolStatus, verifyCustomer } from "./slice";

/** Whether a customer has what is needed to be looked up on Peppol. */
export function canLookUp(customer: {
    customer_type?: string | null;
    vat_number?: string | null;
}): boolean {
    return (
        customer.customer_type === "legal" &&
        (customer.vat_number ?? "").trim() !== ""
    );
}

/**
 * Looks a customer up on Peppol without messages, when Peppol is on.
 * The result, or null when Peppol is off or the provider could not answer
 * (then nothing is stored, so the customer stays "not checked").
 */
export async function lookUpQuietly(
    dispatch: AppDispatch,
    customerId: string,
): Promise<CustomerPeppol | null> {
    const setup = await dispatch(peppolStatus({ silent: true }))
        .unwrap()
        .catch(() => null);
    if (setup?.kind !== "success" || setup.data.data.enabled !== true) {
        return null;
    }
    const result = await dispatch(
        verifyCustomer({ customer_id: customerId, silent: true }),
    )
        .unwrap()
        .catch(() => null);
    return result?.kind === "success" ? result.data.data : null;
}
