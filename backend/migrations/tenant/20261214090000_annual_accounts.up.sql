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

-- Annual accounts for the National Bank (CBSO). See docs/year-end.md, 9d.

-- Legal data of the company that the owner profile does not hold: the
-- legal form and the court of the register of legal persons, as members of
-- the lists of the taxonomy: lgf:m610 = BV, cct:m09 = Gent, afdeling Gent)
-- and the filing date of the latest deed.
CREATE TABLE company_legal_data (
    id          smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    legal_form  varchar(10) NOT NULL DEFAULT '',
    court       varchar(10) NOT NULL DEFAULT '',
    -- Filing date of the latest deed that mentions the publication of the
    -- articles of association or of an amendment (asked by the CBSO).
    last_deed_date date,
    updated_at  timestamptz NOT NULL DEFAULT now()
);
INSERT INTO company_legal_data DEFAULT VALUES;

-- Directors and auditors of the company.
CREATE TABLE company_officers (
    id                uuid PRIMARY KEY     DEFAULT uuidv7(),
    position          integer     NOT NULL,
    kind              varchar(10) NOT NULL CHECK (kind IN ('person', 'company')),
    name              varchar(120) NOT NULL,
    first_name        varchar(60) NOT NULL DEFAULT '',
    enterprise_number varchar(10) NOT NULL DEFAULT '' CHECK (enterprise_number ~ '^([0-9]{10})?$'),
    function          varchar(10) NOT NULL,
    mandate_start     date,
    mandate_end       date,
    street            varchar(120) NOT NULL DEFAULT '',
    number            varchar(20)  NOT NULL DEFAULT '',
    box               varchar(20)  NOT NULL DEFAULT '',
    postal_code       varchar(20)  NOT NULL DEFAULT '',
    city              varchar(80)  NOT NULL DEFAULT '',
    country           varchar(2)   NOT NULL DEFAULT 'BE',
    created_at        timestamptz NOT NULL DEFAULT now(),
    CHECK (mandate_end IS NULL OR mandate_start IS NULL OR mandate_end >= mandate_start)
);

-- The annual account of a fiscal year. The figures from the books are
-- computed each time; only what the books do not hold is kept: the model,
-- the date of the general meeting, the rubrics typed in (code -> value, per
-- period), last year's figures read from an uploaded filing, and the
-- company data and officers as copied at the last save.
CREATE TABLE annual_accounts (
    id                     uuid PRIMARY KEY     DEFAULT uuidv7(),
    fiscal_year_id         uuid        NOT NULL UNIQUE
                               REFERENCES accounting_fiscal_years (id) ON DELETE CASCADE,
    model                  varchar(10) NOT NULL CHECK (model IN ('m87-f', 'm81-f', 'm07-f', 'm01-f')),
    meeting_date           date,
    no_employees           boolean     NOT NULL DEFAULT true,
    manual_current         jsonb       NOT NULL DEFAULT '{}',
    manual_previous        jsonb       NOT NULL DEFAULT '{}',
    previous_filing        jsonb,
    previous_filing_name   varchar(255),
    company                jsonb       NOT NULL DEFAULT '{}',
    officers               jsonb       NOT NULL DEFAULT '[]',
    created_by_id          uuid        NOT NULL REFERENCES users (id),
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now()
);
