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

-- Last year's dates when last year is neither in Obvia nor read from a
-- filing, and whether last year's amounts are the published ones (null:
-- the default, yes for a filing).
ALTER TABLE annual_accounts
    ADD COLUMN previous_start     date,
    ADD COLUMN previous_end       date,
    ADD COLUMN previous_identical boolean,
    ADD CHECK (previous_end IS NULL OR previous_start IS NULL OR previous_end > previous_start);

-- The sub-accounts of the fixed assets for the note of the annual account
-- (acquisition value ...0, revaluation ...8, depreciation ...9), added to
-- companies with the MAR chart where the parent account exists. An added
-- account takes postings unless the company already has longer accounts
-- under it (e.g. 230000 under 230).
INSERT INTO accounting_accounts (code, name, allows_posting, created_by_id)
SELECT v.code,
       CASE WHEN s.language = 'fr' THEN v.name_fr ELSE v.name_nl END,
       NOT EXISTS (SELECT 1 FROM accounting_accounts c
                   WHERE c.code LIKE v.code || '%' AND c.code <> v.code),
       u.id
FROM (VALUES
    ('2100', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2109', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2110', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2119', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2120', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2129', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2200', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2208', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2209', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2210', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2218', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2219', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2220', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2228', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2229', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2230', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2238', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2239', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2500', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2508', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2509', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2510', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2518', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2519', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('2520', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('2528', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('2529', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('230', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('238', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('239', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('240', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('248', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('249', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('260', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('268', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('269', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)'),
    ('270', 'Aanschaffingswaarde', 'Valeur d''acquisition'),
    ('278', 'Geboekte meerwaarden', 'Plus-values actées'),
    ('279', 'Geboekte afschrijvingen en waardeverminderingen (–)', 'Amortissements et réductions de valeur actés (–)')
) AS v(code, name_nl, name_fr)
JOIN accounting_accounts p ON p.code = left(v.code, length(v.code) - 1)
CROSS JOIN (SELECT coalesce((SELECT language FROM invoicing_settings ORDER BY id LIMIT 1), 'nl')
                AS language) s
CROSS JOIN LATERAL (SELECT id FROM users ORDER BY created_at, id LIMIT 1) u
WHERE NOT EXISTS (SELECT 1 FROM accounting_accounts a WHERE a.code = v.code);
