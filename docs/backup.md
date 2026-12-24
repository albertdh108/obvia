# Backup and restore

A backup only counts when it is proven to restore. Obvia has three
commands for it, `obvia_cli backup create`, `verify` and `restore`, and a
restore test that CI runs on every push.

## What Obvia stores

| What | Where | In the backup |
|---|---|---|
| Users, companies (with the login of each company database), memberships, invitations, two-factor secrets (encrypted), recovery codes (hashed), instance audit | the main database (`main_database` in the configuration) | yes, `main.dump` |
| Everything of a company: accounting, invoices, purchases, attachments of purchase invoices (`bytea`), Peppol documents (XML in the database), VAT returns, roles and audit | one database per company, `tenant_<id>`, owned by the login role `tenant_<id>` | yes, `tenants/<id>.dump` |
| The login role of each company database | PostgreSQL (cluster-wide); its name and password are in the main database (`tenants.db_user`, `tenants.db_password`) | recreated by restore from the main database |
| Configuration: secrets, SMTP, Peppol credentials | `config/default.toml` | **no**, see below |
| Log files | `server.log_directory` | no |

Obvia keeps no files outside the databases: attachments and Peppol
documents are in the company database, PDFs are made on request. There is
therefore no file store to back up.

## What must be kept apart: the configuration secrets

The backup does not contain `config/default.toml`. Keep a copy of it in a
safe place separate from the backups (a password manager or a vault), and
copy it again after every change.

| Setting | Needed for | If it is lost |
|---|---|---|
| `auth.two_factor_key` | decrypts the two-factor (TOTP) secrets and checks the recovery codes | every user with two-factor login is locked out of it; reset each one with `obvia_cli access reset-2fa --email ...`, after which they set it up again. The data is not lost. |
| `auth.jwt_secret` | signs the login tokens; without `two_factor_key` it is also the two-factor key | a new secret logs everybody out (harmless). Without `two_factor_key` the two-factor secrets are lost as above. |
| `[secrets] key` (and `[[secrets.previous]]`) | opens the company database passwords sealed in the main database (`docs/security.md`, "Secrets") | **restore cannot open the company databases.** Set a new password on each `tenant_<id>` role by hand and store it with `obvia_cli secrets rotate` after editing the row; keep the key safe instead. |
| `main_database` user and password | the server and these commands connect with it | set a new password on the PostgreSQL role and in the configuration |
| `[peppol]` key and secret | the Peppol access point | request new credentials from the access point |
| `[mail]` SMTP credentials | sending mail | request new credentials from the mail provider |

The password of every company database is in the main database, sealed
with `[secrets] key` when that is set (else in plain text), so it is in the
backup; restore needs the same key in its configuration to open it.

## The backup is confidential

The dumps hold all business data, the password hashes of the users, the
encrypted two-factor secrets and the passwords of the company databases
(sealed when `[secrets] key` is set, else in plain text). `backup create` makes the directory readable by its owner only
(0700/0600). Encrypt every copy that leaves the server, for example with
[age](https://age-encryption.org):

    tar -C /var/backups/obvia/daily -cf - obvia-backup-20261223T020000Z \
      | age -r age1...recipient... > obvia-backup-20261223T020000Z.tar.age

Keep the age private key with the configuration secrets, not with the
backups. Decrypt with `age -d -i key.txt ... | tar -xf -` before `verify` or
`restore`.

The server (when it creates a company) and restore send the company
passwords to PostgreSQL only as SCRAM-SHA-256 verifiers computed by Obvia,
never in plain text, so they do not appear in the server's statement log or
in `pg_stat_statements`. A password that is not printable ASCII is refused
rather than sent (generated passwords are alphanumeric).

## Requirements

- `obvia_cli` of the Obvia version that runs, with the configuration of the
  instance in `config/default.toml` (the commands use `main_database`).
- `pg_dump` and `pg_restore` of at least the major version of the
  PostgreSQL server, in `PATH` or in the directory `OBVIA_PG_BIN_DIR`
  (e.g. `/usr/lib/postgresql/18/bin`). An older client is refused with a
  message.
- `create` reads every database; `verify` needs a user that may create
  databases (`CREATEDB`); `restore` also needs `CREATEROLE`. The user of
  `main_database` has both, because the server creates companies with it.

The Docker image (`backend/Dockerfile`) contains `obvia_server`,
`/opt/obvia_cli` and the PostgreSQL client of major version 18 from the
PostgreSQL apt repository (`PG_MAJOR` build argument, signing key pinned by
checksum), with `OBVIA_PG_BIN_DIR` set. The commands run inside the
container, with its configuration (`/opt/config/default.toml`); mount a
volume for the backups:

    docker compose exec -w /opt backend /opt/obvia_cli backup create --dir /backups
    docker compose exec -w /opt backend /opt/obvia_cli backup verify /backups/obvia-backup-...

Build the image with `--build-arg OBVIA_GIT_COMMIT=$(git rev-parse HEAD)`
so the manifests name the commit (the build context has no `.git`; else
`unknown`). Outside Docker, run `obvia_cli` from the directory that holds
`config/default.toml`.

## Making a backup

    obvia_cli backup create --dir /var/backups/obvia

It creates `/var/backups/obvia/obvia-backup-<UTC time>/` with:

| File | Content |
|---|---|
| `main.dump` | the main database, `pg_dump` custom format |
| `tenants/<company id>.dump` | each company database |
| `manifest.json` | Obvia version and git commit, PostgreSQL and `pg_dump` versions, start and end time; per database the applied migrations, the row count and a checksum of every table, the value of every sequence (a lower bound, see below) and the sequences already behind their column; the list of files with size and sha256; the companies not in the backup and why |
| `manifest.sha256` | the sha256 of `manifest.json`; `verify` and `restore` refuse a manifest that does not match it |

`create` also prints the manifest's sha256. Record it apart from the backup
(the backup log, a password manager): `verify` and `restore` take it as
`--manifest-sha256` and then refuse a manifest that was changed together
with `manifest.sha256`.

The directory appears only when everything succeeded (it is written as
`.obvia-backup-....partial` first). A `.partial` directory of a killed run
that is older than a day and belongs to the same user is removed at the
next `create`. Deleted companies (their database is dropped) and
self-hosted companies (their database runs elsewhere; back it up there) are
listed under `skipped`.

The checksum of a table is an md5 over the md5 hashes of its rows (text
form, fixed session settings), sorted byte-wise in groups, so it does not
depend on the physical order of the rows and has no size limit for the
table; one row must stay below PostgreSQL's 1 GB text limit in its text
form (an attachment is at most 10 MB).

### Consistency

Each database is dumped from an exported snapshot (`pg_export_snapshot`,
`pg_dump --snapshot`), and the counts and checksums of the manifest are read
in that same snapshot. Each dump is therefore internally consistent and the
manifest describes exactly what its tables hold, even while the server
keeps working; no downtime is needed. The snapshot session has no statement,
lock or idle-in-transaction timeout, whatever the role or server sets.

Sequences are not transactional: `pg_dump` reads their values when it
starts, not in the snapshot. The manifest records them just before
`pg_dump` starts, so a sequence that moves in between (a new document
number) is restored with a higher value. Verify and restore accept a value
that is at least the manifest's, and check that no sequence is behind the
largest value of the column that owns it (unless it already was in the
backup).

PostgreSQL has no snapshot across databases. The main database is dumped
first, then the companies one after the other, from the company list of the
main dump. A company created during the backup is not in it (it is in the
next one). A change in a company after the main dump, such as a new member
who then posts something, can make a company dump a little newer than the
main dump; the company data itself is always whole. For a backup that is
exactly one moment across all databases, stop the server (maintenance page)
during the backup; it takes seconds to minutes for a small installation.

## Verifying a backup

    obvia_cli backup verify /var/backups/obvia/obvia-backup-20261223T020000Z

1. Every file against the manifest: present, size, sha256.
2. Every dump restored into a scratch database (`obvia_verify_<pid>_0`,
   `_1`, ...) on the configured server, its content compared with the
   manifest (migrations, row count and checksum of every table, sequences
   at least the manifest's value and not behind their column), and the
   scratch database dropped again.

What is not compared: the schema itself (functions, triggers, indexes,
constraints, comments, grants). `pg_restore --single-transaction
--exit-on-error` fails on any object it cannot create, and the migration
versions must match, but a changed trigger body with the same migration
history would not be noticed.

It ends with `backup good` or lists every problem and exits with an error.
`--files-only` does only step 1 (no database needed, e.g. on the off-site
copy). Run `verify` on the server that holds the data or on a separate
PostgreSQL server; it never touches the instance's own databases.

## Restoring

Into an empty PostgreSQL server (after a loss, or onto a new server):

    obvia_cli backup restore /var/backups/obvia/obvia-backup-20261223T020000Z

Every check runs before anything existing is touched:

1. The manifest against `manifest.sha256` (and `--manifest-sha256`), the
   files against the manifest, and that this Obvia version knows every
   migration of the backup (else: use the version of the manifest or
   newer).
2. The names: each company role and database must be `tenant_` followed by
   the 32 hex digits of the company id, as the server names them; never
   `postgres`, `template0`, `template1`, the maintenance database or the
   main database; an existing role must not be a superuser or the
   restoring user.
3. `pg_restore --list` of every dump (the archive is readable by this
   `pg_restore`), and the rights of the user (`CREATEDB`, `CREATEROLE`, and
   admin rights on existing company roles).
4. Existing databases: refused without `--overwrite`. With `--overwrite`,
   refused while other sessions are connected to them (stop the server
   first), unless `--force`, which disconnects them.

Then:

5. Everything is restored under temporary names (`obvia_restore_<pid>_0`,
   ...): the main database, and for each company its login role (created
   with the password from the restored main database, sent as a SCRAM
   verifier, never in plain text), granted
   to the configured user, and its database owned by that role, restored as
   that role. Every database is compared with the manifest. A failure here
   drops the temporary databases and the roles just created: the server is
   as before.
6. The swap: existing databases are renamed away, the new ones renamed to
   their names, the old ones dropped. If a rename fails (a session
   connected in between), the renames are undone.
7. Roles that existed get the password of the backup; every company is
   opened through its own login, as the server connects.
8. Reports companies whose stored host and port (`tenants.db_host`,
   `db_port`) differ from the configured server. If the server must reach
   them at the configured address, give `--repoint-tenants`.

Stop the server (maintenance page) before a restore with `--overwrite`:
what it writes after the backup is lost by the restore anyway, and its
connections block the swap.

Then start the server of the same (or a newer) version: it applies newer
migrations, if any. Restore the configuration file from its safe copy
first; without the same `auth.two_factor_key` the two-factor logins must be
reset (see the table above).

## How often, how long, where

| | Recommendation |
|---|---|
| Frequency | daily, at night, from cron or a systemd timer; also right before every upgrade (the update procedure) |
| Retention | 14 daily, 8 weekly, 12 monthly; keep the year-end backups for the legal retention period of the accounting (7 or 10 years depending on the country) |
| Off-site | an encrypted copy (age, above) to another provider or location, every day; check it with `verify --files-only` there |
| Verify | `verify` after every backup (it restores into scratch databases); alert when it fails |
| Restore drill | quarterly, see below |

A cron line that backs up and verifies into `daily/`, keeps 14 days there,
and copies the backup of the first of the month to `monthly/` (example; a
`%` must be escaped in crontab):

    15 2 * * * cd /opt/obvia && ./obvia_cli backup create --dir /var/backups/obvia/daily \
      && b="$(ls -d /var/backups/obvia/daily/obvia-backup-* | tail -1)" \
      && ./obvia_cli backup verify "$b" \
      && { [ "$(date +\%d)" != 01 ] || cp -a "$b" /var/backups/obvia/monthly/; } \
      && find /var/backups/obvia/daily -maxdepth 1 -name 'obvia-backup-*' -mtime +14 -exec rm -rf {} +

The retention rule touches only `daily/`. Thin out `monthly/` by hand or
with its own rule (12 months), and copy the backup taken after each
year-end closing to a `yearly/` directory (and off-site) that no rule
touches, for the legal retention period.

## Recovery targets

Proposed defaults, for the owner to confirm (`open-points.md`):

| Target | Value | What it rests on |
|---|---|---|
| RPO (data that may be lost) | 24 hours | the nightly backup; work of the day after it is lost when the server and its disk are lost. Re-entering a day of invoices, statements and payments is possible from the PDFs, CODA files and bank; a shorter RPO needs WAL archiving (point-in-time recovery), not offered by `obvia_cli` |
| RTO (time until users work again) | 4 hours during office hours | a new server or container, PostgreSQL of the same major version, the off-site copy and the secrets from their safe copy, `obvia_cli backup restore`, the server and the screens; the restore drill measures it |
| Backup right before an upgrade | always | the update procedure; it makes the RPO of an upgrade zero |

The restore drill writes down how long each step took; when it takes
longer than the RTO, the procedure (or the target) changes.

## Restore drill

Quarterly, and after a change to the server or to PostgreSQL:

1. Take the latest off-site copy (not the local one), decrypt it.
2. Start an empty PostgreSQL of the same major version on another machine
   (or a container), and a configuration that points `main_database` at it
   and has the instance's secrets from their safe copy.
3. `obvia_cli backup restore <dir>`; then start `obvia_server` on it.
4. Log in as a user with two-factor login, open a company, compare the
   trial balance and the last VAT return with production at the backup
   time.
5. Write down the date, the backup used, how long it took (against the
   RTO above), the age of the backup (against the RPO) and what went
   wrong; remove the drill server.

## The restore test

`backup::db_tests::backup_and_restore_on_a_database` runs in
`backend/testing/db_tests.sh`, so CI runs it on every push (the database
job, with the PostgreSQL 18 `pg_dump` and `pg_restore`; `ci.md`). On a scratch
PostgreSQL server it

- builds an instance: a main database with a user who has two-factor login
  (secret encrypted with a configured key) and two companies, each with its
  own login role and database, final sales invoices, purchase invoices with
  attachments (300 KB and smaller), and in one company a closed VAT return
  with its settlement entry;
- backs up and checks the manifest (companies, files, migrations, rows);
- verifies the backup (scratch restore and comparison), and finds a damaged
  copy (one byte changed) by its sha256; restore refuses the damaged copy;
- moves a sequence between the reading of the sequences and `pg_dump`, and
  checks that verify and restore accept the higher restored value;
- removes a stale `.partial` directory of a killed run, keeps a young one;
- checks the manifest against its sha256, also the one kept apart;
- checks that restore refuses to overwrite existing databases, and refuses
  a manifest that names role `postgres` or database `template1`;
- drops the databases and the company roles (the loss), restores, and
  compares with the manifest;
- starts the server state on the restored data (migrations, one pool per
  company through the restored roles), compares the trial balance, invoices,
  VAT returns and attachments (bytes against their sha256) with those before
  the backup, logs in through the API with password and second factor,
  opens a company and reads its VAT returns;
- shows that another two-factor key cannot open the restored secret;
- shows that an `--overwrite` whose checks fail leaves the live databases
  untouched: a dump `pg_restore` cannot read (refused before anything is
  created), and a manifest that differs from the dumps (found under the
  temporary names, which are removed);
- shows that a change after the restore is found by the comparison;
- with the server still connected, refuses `--overwrite`, then restores
  with `--overwrite --force` over the existing databases and roles.

Next to it, `a_new_company_role_logs_in_with_its_scram_verifier` creates a
company role the way the server does and checks that PostgreSQL stores a
SCRAM verifier and that the role logs in with its password; a unit test
checks that the statement holds the verifier and not the password.

It does not cover: the HTTP server process and the frontend (the API
router is called directly); self-hosted companies; a restore onto another
PostgreSQL major version; the off-site copy and its encryption; the cron
job and its alerting; a backup taken while users are working (the snapshot
guarantees are PostgreSQL's); the schema objects themselves (see Verifying).
The restore drill covers the rest.

A failed run leaves its databases and roles (`obvia_scratch_bk_<pid>_*`)
on the test server; drop them by hand.

## Replaced scripts

`operations/db/backup.sh` and `restore.sh` (upstream) dump the whole
cluster with `pg_dumpall` into one SQL file, without a manifest or
verification. They still work for a cluster used only by Obvia, but
`obvia_cli backup` is the supported way: it checks what it restores.
