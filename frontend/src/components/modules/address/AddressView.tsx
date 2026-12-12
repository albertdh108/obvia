/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import { type Address } from "@/components/modules/address/lib/interface";
import { useTranslation } from "react-i18next";
import {
    addressFormatFor,
    useCountries,
} from "@/components/modules/countries/lib/use_countries";

interface AddressViewProps {
    value: Address | null | undefined;
}

/** One line in the style of the address's country (`line_style`). */
export default function AddressView({ value }: AddressViewProps) {
    const { t } = useTranslation();
    const format = addressFormatFor(useCountries(), value?.country_code);
    // Until the formats are loaded the street comes first, the most common
    // style.
    const streetFirst =
        (format?.line_style ?? "street_first") === "street_first";
    const displayAddress = (): string => {
        let address = "";
        if (value !== null && typeof value !== "undefined" && streetFirst) {
            // e.g. "Kerkstraat 20 bus 3, BE-3400 Landen"; with the
            // addition of the format, "Kerkstraat 20 A, NL-1012 AB Amsterdam".
            const addition =
                format?.house_number_addition === "building"
                    ? value.building?.trim()
                    : null;
            const line = [
                value.name_of_public_space,
                value.house_number?.trim(),
                addition,
            ]
                .filter((part) => part)
                .join(" ");
            const box = value.door
                ? ` ${t("address.box_part", { value: value.door })}`
                : "";
            const place = `${value.country_code}-${value.postal_code} ${value.settlement}`;
            return line ? `${line}${box}, ${place}` : place;
        }
        if (value !== null && typeof value !== "undefined") {
            address += `${value.country_code}${value.postal_code} ${value.settlement},`;

            if (value.mailbox !== null) {
                address += ` ${t("address.po_box_part", { value: value.mailbox })}`;
            }

            if (value.topographic_number !== null) {
                address += ` ${t("address.land_registry_part", { value: value.topographic_number })}`;
            }

            if (value.name_of_public_space !== null) {
                address += ` ${value.name_of_public_space}`;
            }

            if (value.type_of_public_space !== null) {
                address += ` ${value.type_of_public_space}`;
            }

            if (value.house_number !== null) {
                address += ` ${value.house_number}.`;
            }

            if (value.building !== null) {
                if (
                    value.stairway === null &&
                    value.floor === null &&
                    value.door === null
                ) {
                    address += ` ${t("address.building_part", { value: value.building })}`;
                } else {
                    address += ` ${t("address.building_part", { value: value.building })},`;
                }
            }

            if (value.stairway !== null) {
                if (value.floor === null && value.door === null) {
                    address += ` ${t("address.stairway_part", { value: value.stairway })}`;
                } else {
                    address += ` ${t("address.stairway_part", { value: value.stairway })},`;
                }
            }

            if (value.floor !== null) {
                if (value.door === null) {
                    address += ` ${t("address.floor_part", { value: value.floor })}`;
                } else {
                    address += ` ${t("address.floor_part", { value: value.floor })},`;
                }
            }

            if (value.door !== null) {
                address += ` ${t("address.door_part", { value: value.door })}`;
            }
        }
        if (address === "") {
            return "N/A";
        }
        return address;
    };

    return <>{displayAddress()}</>;
}
