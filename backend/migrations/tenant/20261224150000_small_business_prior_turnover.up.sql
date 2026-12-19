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

-- The owner's figures for the turnover the books in Obvia do not hold, for
-- the small business exemption (Wet OB art. 25a lid 1: not more than the
-- limit in the previous calendar year and in the current one): part 'year'
-- is a whole calendar year (the year before the start), part
-- 'before_books' the part of a year before the books start (1 January to
-- the day before). Append-only: a new figure is a new row; the last one of
-- a year and part counts, and who entered it and when stays
-- (backend/src/countries/small_business.rs).
CREATE TABLE small_business_prior_turnover
(
    id            uuid PRIMARY KEY        DEFAULT uuidv7(),
    year          integer        NOT NULL CHECK (year BETWEEN 1900 AND 9999),
    part          varchar(16)    NOT NULL CHECK (part IN ('year', 'before_books')),
    amount        numeric(15, 2) NOT NULL CHECK (amount >= 0),
    entered_by_id uuid           NOT NULL REFERENCES users (id),
    entered_at    timestamptz    NOT NULL DEFAULT now()
);

CREATE INDEX idx_small_business_prior_turnover_year
    ON small_business_prior_turnover (year, part, entered_at);

CREATE FUNCTION small_business_prior_turnover_append_only() RETURNS trigger AS
$$
BEGIN
    RAISE EXCEPTION 'An entered turnover cannot be changed: enter a new figure';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER small_business_prior_turnover_no_update_or_delete
    BEFORE UPDATE OR DELETE
    ON small_business_prior_turnover
    FOR EACH ROW
EXECUTE FUNCTION small_business_prior_turnover_append_only();

CREATE TRIGGER small_business_prior_turnover_no_truncate
    BEFORE TRUNCATE
    ON small_business_prior_turnover
    FOR EACH STATEMENT
EXECUTE FUNCTION small_business_prior_turnover_append_only();
