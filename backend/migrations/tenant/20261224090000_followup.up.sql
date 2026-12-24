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

-- Payment follow-up of overdue customer invoices (docs/followup.md). The
-- flow and the names follow Odoo (follow-up levels, follow-up report,
-- next reminder, "do it later", excluded customers); the rule of the
-- levels and the history follow OCA account_credit_control (AGPL-3.0),
-- rebuilt here. Nothing here books anything: an interest invoice is a
-- draft sales invoice made on request.

CREATE TABLE followup_settings (
    id                      boolean PRIMARY KEY DEFAULT true CHECK (id),
    -- The automatic follow-up (a background job) sends the levels marked
    -- automatic by e-mail; off until the company switches it on.
    automatic               boolean        NOT NULL DEFAULT false,
    -- No reminder for an open amount below this (OCA: 0.10).
    tolerance               numeric(15, 2) NOT NULL DEFAULT 0.10 CHECK (tolerance >= 0),
    -- The general terms contain a damages clause for consumers: only then
    -- interest and a lump sum may be charged to a consumer (BE: book XIX).
    consumer_damages_clause boolean        NOT NULL DEFAULT false,
    updated_at              timestamptz    NOT NULL DEFAULT now()
);
INSERT INTO followup_settings DEFAULT VALUES;

CREATE TABLE followup_levels (
    id           uuid PRIMARY KEY     DEFAULT uuidv7(),
    sequence     integer     NOT NULL CHECK (sequence > 0),
    -- Days after the due date.
    days         integer     NOT NULL CHECK (days BETWEEN -365 AND 3650),
    send_email   boolean     NOT NULL DEFAULT true,
    print_letter boolean     NOT NULL DEFAULT false,
    automatic    boolean     NOT NULL DEFAULT false,
    add_interest boolean     NOT NULL DEFAULT false,
    -- Per language (nl, fr, en, hu): the name and the text of the letter.
    names        jsonb       NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(names) = 'object'),
    texts        jsonb       NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(texts) = 'object'),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT followup_levels_sequence_key UNIQUE (sequence) DEFERRABLE INITIALLY DEFERRED
);
CREATE TRIGGER update_updated_at_on_followup_levels_table
    BEFORE UPDATE ON followup_levels
    FOR EACH ROW EXECUTE FUNCTION update_updated_at();

INSERT INTO followup_levels (sequence, days, send_email, print_letter, add_interest, names, texts) VALUES
 (1, 15, true, false, false,
  '{"nl": "Eerste herinnering", "fr": "Premier rappel", "en": "First reminder", "hu": "Első emlékeztető"}',
  '{"nl": "Volgens onze gegevens zijn de onderstaande facturen nog niet betaald. Wellicht is dit aan uw aandacht ontsnapt. Wij vragen u het openstaande bedrag zo spoedig mogelijk te betalen. Hebt u intussen betaald, dan mag u dit bericht als onbestaand beschouwen.",
    "fr": "Selon nos données, les factures ci-dessous ne sont pas encore payées. Cela vous a peut-être échappé. Nous vous prions de régler le montant ouvert dans les meilleurs délais. Si vous avez payé entre-temps, veuillez ne pas tenir compte de ce message.",
    "en": "According to our records the invoices below have not been paid yet. This may have escaped your attention. Please pay the open amount as soon as possible. If you have paid in the meantime, please disregard this message.",
    "hu": "Nyilvántartásunk szerint az alábbi számlák még nincsenek kiegyenlítve. Lehet, hogy ez elkerülte a figyelmét. Kérjük, a nyitott összeget mielőbb fizesse meg. Ha időközben fizetett, kérjük, tekintse tárgytalannak ezt az üzenetet."}'),
 (2, 30, true, true, false,
  '{"nl": "Tweede herinnering", "fr": "Deuxième rappel", "en": "Second reminder", "hu": "Második emlékeztető"}',
  '{"nl": "Ondanks onze eerste herinnering hebben wij de betaling van de onderstaande facturen nog niet ontvangen. Wij vragen u het openstaande bedrag binnen acht dagen te betalen.",
    "fr": "Malgré notre premier rappel, nous n''avons pas encore reçu le paiement des factures ci-dessous. Nous vous prions de régler le montant ouvert dans les huit jours.",
    "en": "Despite our first reminder we have not yet received payment of the invoices below. Please pay the open amount within eight days.",
    "hu": "Első emlékeztetőnk ellenére az alábbi számlák kiegyenlítése még nem érkezett meg. Kérjük, a nyitott összeget nyolc napon belül fizesse meg."}'),
 (3, 45, true, true, true,
  '{"nl": "Ingebrekestelling", "fr": "Mise en demeure", "en": "Formal notice", "hu": "Fizetési felszólítás"}',
  '{"nl": "Ondanks onze herinneringen blijven de onderstaande facturen onbetaald. Wij stellen u hierbij in gebreke en vragen u het openstaande bedrag, vermeerderd met de verschuldigde interest en vergoeding, binnen acht dagen te betalen. Zonder betaling zijn wij genoodzaakt verdere stappen te zetten.",
    "fr": "Malgré nos rappels, les factures ci-dessous restent impayées. Par la présente, nous vous mettons en demeure de payer le montant ouvert, majoré des intérêts et de l''indemnité dus, dans les huit jours. À défaut de paiement, nous serons contraints de prendre d''autres mesures.",
    "en": "Despite our reminders the invoices below remain unpaid. We hereby give you formal notice to pay the open amount, plus the interest and compensation due, within eight days. Without payment we will have to take further steps.",
    "hu": "Emlékeztetőink ellenére az alábbi számlák továbbra is kiegyenlítetlenek. Felszólítjuk, hogy a nyitott összeget a felszámított kamattal és kártérítéssel együtt nyolc napon belül fizesse meg. Fizetés hiányában további lépéseket kell tennünk."}');

-- Per customer (Odoo: the follow-up fields on the contact): excluded
-- from the follow-up, the next reminder postponed ("do it later"), a note.
CREATE TABLE followup_partners (
    customer_id     uuid PRIMARY KEY REFERENCES customers (id),
    excluded        boolean     NOT NULL DEFAULT false,
    postponed_until date,
    note            text        NOT NULL DEFAULT '',
    updated_by_id   uuid REFERENCES users (id),
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- Disputed or blocked items: never in a reminder.
CREATE TABLE followup_blocked (
    id              uuid PRIMARY KEY     DEFAULT uuidv7(),
    invoice_id      uuid UNIQUE REFERENCES invoices (id),
    opening_item_id uuid UNIQUE REFERENCES opening_items (id),
    note            text        NOT NULL DEFAULT '',
    blocked_by_id   uuid        NOT NULL REFERENCES users (id),
    blocked_at      timestamptz NOT NULL DEFAULT now(),
    CHECK (num_nonnulls(invoice_id, opening_item_id) = 1)
);

-- What was sent: one row per e-mail or letter, with the printed content
-- (`payload`) so the letter can be shown again as it was. Nobody changes
-- or deletes it, except the status of an e-mail (the outbox): it is
-- recorded as `sending` and committed before the mail server is called,
-- then marked `sent` or `failed`. A `failed` one does not count (its
-- lines are voided, the level can be sent again); one that stays
-- `sending` (the server stopped in between) is never sent again by
-- itself and counts as sent.
CREATE TABLE followup_communications (
    id             uuid PRIMARY KEY        DEFAULT uuidv7(),
    customer_id    uuid           NOT NULL REFERENCES customers (id),
    -- The level as it was (no foreign key: levels can be removed later).
    level_id       uuid           NOT NULL,
    level_sequence integer        NOT NULL,
    level_days     integer        NOT NULL,
    level_name     varchar(255)   NOT NULL DEFAULT '',
    channel        varchar(10)    NOT NULL CHECK (channel IN ('email', 'letter')),
    email_to       varchar(320),
    language       varchar(5)     NOT NULL,
    actor_kind     varchar(10)    NOT NULL CHECK (actor_kind IN ('user', 'system')),
    sent_by_id     uuid REFERENCES users (id),
    sent_at        timestamptz    NOT NULL DEFAULT now(),
    sent_on        date           NOT NULL,
    total_open     numeric(15, 2) NOT NULL,
    total_charges  numeric(15, 2) NOT NULL DEFAULT 0,
    payload        jsonb          NOT NULL,
    status         varchar(10)    NOT NULL DEFAULT 'sent' CHECK (status IN ('sending', 'sent', 'failed')),
    status_at      timestamptz    NOT NULL DEFAULT now(),
    CHECK ((actor_kind = 'user') = (sent_by_id IS NOT NULL)),
    CHECK ((channel = 'email') = (email_to IS NOT NULL)),
    CHECK (channel = 'email' OR status = 'sent')
);
CREATE INDEX idx_followup_communications_customer ON followup_communications (customer_id, sent_at);

-- The items of a communication. The level is kept by its id and its days
-- (not its place in the list: adding or removing a level does not move
-- the history). `advanced`: the item reached this level with it; never
-- twice the same level for the same item. `void`: the e-mail failed.
CREATE TABLE followup_lines (
    id               uuid PRIMARY KEY        DEFAULT uuidv7(),
    communication_id uuid           NOT NULL REFERENCES followup_communications (id),
    invoice_id       uuid REFERENCES invoices (id),
    opening_item_id  uuid REFERENCES opening_items (id),
    level_id         uuid           NOT NULL,
    level_days       integer        NOT NULL,
    advanced         boolean        NOT NULL,
    void             boolean        NOT NULL DEFAULT false,
    due_date         date           NOT NULL,
    open_amount      numeric(15, 2) NOT NULL,
    interest         numeric(15, 2) NOT NULL DEFAULT 0,
    indemnity        numeric(15, 2) NOT NULL DEFAULT 0,
    CHECK (num_nonnulls(invoice_id, opening_item_id) = 1)
);
CREATE INDEX idx_followup_lines_communication ON followup_lines (communication_id);
CREATE INDEX idx_followup_lines_invoice ON followup_lines (invoice_id) WHERE invoice_id IS NOT NULL;
CREATE INDEX idx_followup_lines_opening_item ON followup_lines (opening_item_id) WHERE opening_item_id IS NOT NULL;
CREATE UNIQUE INDEX followup_lines_invoice_level ON followup_lines (invoice_id, level_id)
    WHERE advanced AND NOT void AND invoice_id IS NOT NULL;
CREATE UNIQUE INDEX followup_lines_opening_item_level ON followup_lines (opening_item_id, level_id)
    WHERE advanced AND NOT void AND opening_item_id IS NOT NULL;

-- The interest invoices: per overdue item, the interest invoiced up to
-- which day and the indemnity invoiced, so the next interest invoice
-- starts the day after and charges the indemnity once. The interest
-- invoice itself is no item of the follow-up. Deleting the draft interest
-- invoice deletes these rows.
CREATE TABLE followup_interest_lines (
    id                  uuid PRIMARY KEY        DEFAULT uuidv7(),
    interest_invoice_id uuid           NOT NULL REFERENCES invoices (id) ON DELETE CASCADE,
    invoice_id          uuid REFERENCES invoices (id),
    opening_item_id     uuid REFERENCES opening_items (id),
    interest_from       date,
    interest_until      date           NOT NULL,
    interest            numeric(15, 2) NOT NULL DEFAULT 0,
    indemnity           numeric(15, 2) NOT NULL DEFAULT 0,
    created_at          timestamptz    NOT NULL DEFAULT now(),
    CHECK (num_nonnulls(invoice_id, opening_item_id) = 1)
);
CREATE INDEX idx_followup_interest_lines_invoice ON followup_interest_lines (interest_invoice_id);
CREATE INDEX idx_followup_interest_lines_item_invoice ON followup_interest_lines (invoice_id) WHERE invoice_id IS NOT NULL;
CREATE INDEX idx_followup_interest_lines_item_opening ON followup_interest_lines (opening_item_id) WHERE opening_item_id IS NOT NULL;

-- What happened apart from sending: postponed, excluded, blocked, levels
-- and settings changed, interest invoices made, automatic runs that
-- skipped a customer. Nobody changes or deletes it.
CREATE TABLE followup_events (
    id            uuid PRIMARY KEY     DEFAULT uuidv7(),
    at            timestamptz NOT NULL DEFAULT now(),
    actor_kind    varchar(10) NOT NULL CHECK (actor_kind IN ('user', 'system')),
    actor_user_id uuid REFERENCES users (id),
    customer_id   uuid REFERENCES customers (id),
    event         varchar(32) NOT NULL CHECK (event IN
        ('postponed', 'excluded', 'included', 'blocked', 'unblocked', 'note_changed',
         'levels_changed', 'settings_changed', 'interest_invoice', 'auto_skipped')),
    detail        jsonb       NOT NULL DEFAULT '{}'::jsonb,
    CHECK ((actor_kind = 'user') = (actor_user_id IS NOT NULL))
);
CREATE INDEX idx_followup_events_customer ON followup_events (customer_id, at);

CREATE OR REPLACE FUNCTION followup_append_only() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    RAISE EXCEPTION 'the follow-up history cannot be changed or deleted' USING ERRCODE = 'check_violation';
END;
$$;

-- The outbox: an e-mail being sent becomes sent or failed, nothing else.
CREATE OR REPLACE FUNCTION followup_communication_status() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF OLD.status = 'sending' AND NEW.status IN ('sent', 'failed')
            AND (to_jsonb(NEW) - 'status' - 'status_at') = (to_jsonb(OLD) - 'status' - 'status_at') THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION 'the follow-up history cannot be changed or deleted' USING ERRCODE = 'check_violation';
END;
$$;

-- The lines of a failed e-mail are voided, nothing else.
CREATE OR REPLACE FUNCTION followup_line_void() RETURNS trigger
    LANGUAGE plpgsql AS
$$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF NOT OLD.void AND NEW.void AND (to_jsonb(NEW) - 'void') = (to_jsonb(OLD) - 'void') THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION 'the follow-up history cannot be changed or deleted' USING ERRCODE = 'check_violation';
END;
$$;

CREATE TRIGGER followup_communications_append_only
    BEFORE UPDATE OR DELETE ON followup_communications
    FOR EACH ROW EXECUTE FUNCTION followup_communication_status();
CREATE TRIGGER followup_lines_append_only
    BEFORE UPDATE OR DELETE ON followup_lines
    FOR EACH ROW EXECUTE FUNCTION followup_line_void();
CREATE TRIGGER followup_events_append_only
    BEFORE UPDATE OR DELETE ON followup_events
    FOR EACH ROW EXECUTE FUNCTION followup_append_only();
