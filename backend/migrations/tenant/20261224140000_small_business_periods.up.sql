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

-- The small business exemption (the Dutch KOR) as history: each period it
-- applied, from its first day to its last (open while it applies). A
-- document is judged by the period of its date, so turning the exemption
-- off does not change the past (backend/src/countries/small_business.rs).
CREATE TABLE small_business_periods (
    id         uuid PRIMARY KEY DEFAULT uuidv7(),
    start_date date        NOT NULL,
    end_date   date,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (end_date IS NULL OR end_date >= start_date)
);

-- Periods never overlap; at most one is open.
ALTER TABLE small_business_periods ADD CONSTRAINT small_business_periods_no_overlap
    EXCLUDE USING gist (daterange(start_date, end_date, '[]') WITH &&);
CREATE UNIQUE INDEX small_business_periods_one_open
    ON small_business_periods ((true)) WHERE end_date IS NULL;

INSERT INTO small_business_periods (start_date)
SELECT start_date FROM small_business_exemption WHERE enabled AND start_date IS NOT NULL;

DROP TABLE small_business_exemption;
