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

-- The company's country, which chooses its country pack
-- (docs/country-pack.md). Derived once here from the owner profile, the
-- way the server derived it before: the two letters in front of the VAT
-- number, else the country of the billing address (EL is stored as GR).
-- A company without either gets no row; the server then derives the
-- country as before until the owner chooses it (onboarding, step A7).

CREATE TABLE company_country (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    country_code varchar(2) NOT NULL CHECK (country_code ~ '^[A-Z]{2}$'),
    -- true: derived by this migration; false: chosen by the owner.
    derived boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO company_country (country_code, derived)
SELECT CASE WHEN d.country = 'EL' THEN 'GR' ELSE d.country END, true
FROM (
    SELECT CASE
               WHEN left(o.vat, 2) ~ '^[A-Z]{2}$' THEN left(o.vat, 2)
               WHEN length(upper(btrim(a.country_code))) = 2 THEN upper(btrim(a.country_code))
           END AS country
    FROM (
        SELECT upper(regexp_replace(coalesce(vat_number, ''), '\s', '', 'g')) AS vat,
               billing_address
        FROM owner_profile
        ORDER BY id
        LIMIT 1
    ) o
    LEFT JOIN address a ON a.id = o.billing_address
) d
WHERE d.country ~ '^[A-Z]{2}$';
