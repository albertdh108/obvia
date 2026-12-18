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

-- Every invitation e-mail (new or resent), for the limits against mail
-- spam (R4a security review): per invitation, per inviter across
-- companies and per recipient across companies. `delivered` is false when
-- the recipient limit held the e-mail back (the inviter gets the same
-- answer).
CREATE TABLE invitation_sends
(
    id            uuid PRIMARY KEY      DEFAULT uuidv7(),
    invitation_id uuid         NOT NULL REFERENCES invitations (id),
    sent_by       uuid         NOT NULL REFERENCES users (id),
    recipient     varchar(255) NOT NULL CHECK (recipient = lower(recipient)),
    delivered     boolean      NOT NULL,
    sent_at       timestamptz  NOT NULL DEFAULT now()
);

CREATE INDEX idx_invitation_sends_invitation ON invitation_sends (invitation_id, sent_at);
CREATE INDEX idx_invitation_sends_sender ON invitation_sends (sent_by, sent_at);
CREATE INDEX idx_invitation_sends_recipient ON invitation_sends (recipient, sent_at);
