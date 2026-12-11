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

-- Fiches 281.50 (fees, commissions) for Belcotax-on-web. See docs/year-end.md, 9c.

-- The box of fiche 281.50 that costs on an account feed (empty: none).
ALTER TABLE accounting_accounts
    ADD COLUMN fiche_28150_box varchar(4)
        CHECK (fiche_28150_box IN ('2060', '2061', '2062', '2063'));

-- A supplier who gets a fiche 281.50: the row exists while the flag is set
-- and is removed with it, so the personal data does not stay behind. The
-- national register number is only kept here and only written to the file.
CREATE TABLE fiche_28150_beneficiaries (
    customer_id     uuid PRIMARY KEY REFERENCES customers (id) ON DELETE CASCADE,
    first_name      varchar(50)  NOT NULL DEFAULT '',
    last_name       varchar(50)  NOT NULL DEFAULT '',
    national_number varchar(11) CHECK (national_number ~ '^[0-9]{11}$'),
    birth_date      date,
    birth_place     varchar(255) NOT NULL DEFAULT '',
    profession      varchar(100) NOT NULL DEFAULT '',
    created_by_id   uuid         NOT NULL REFERENCES users (id),
    created_at      timestamptz  NOT NULL DEFAULT now(),
    updated_at      timestamptz  NOT NULL DEFAULT now()
);
