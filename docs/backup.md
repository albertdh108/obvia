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
| `main_database` user and password | the server and these commands connect with it | set a new password on the PostgreSQL role and in the configuration |
| `[peppol]` key and secret | the Peppol access point | request new credentials from the access point |
| `[mail]` SMTP credentials | sending mail | request new credentials from the mail provider |

The password of every company database is in the main database, so it is
in the backup and restore needs nothing else for it.

## The backup is confidential

The dumps hold all business data, the password hashes of the users, the
encrypted two-factor secrets and the passwords of the company databases in
plain text. `backup create` makes the directory readable by its owner only
(0700/0600). Encrypt every copy that leaves the server, for example with
[age](https://age-encryption.org):

    tar -C /var/backups/obvia -cf - obvia-backup-20261223T020000Z \
      | age -r age1...recipient... > obvia-backup-20261223T020000Z.tar.age

Keep the age private key with the configuration secrets, not with the
backups. Decrypt with `age -d -i key.txt ... | tar -xf -` before `verify` or
`restore`.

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

The Docker image contains only `obvia_server`. Run `obvia_cli` on the host
(or a separate container) that reaches the database server, with the same
configuration.

## Making a backup

    obvia_cli backup create --dir /var/backups/obvia

It creates `/var/backups/obvia/obvia-backup-<UTC time>/` with:

| File | Content |
|---|---|
| `main.dump` | the main database, `pg_dump` custom format |
| `tenants/<company id>.dump` | each company database |
| `manifest.json` | Obvia version and git commit, PostgreSQL and `pg_dump` versions, start and end time; per database the applied migrations, the row count and a checksum of every table and the value of every sequence; the list of files with size and sha256; the companies not in the backup and why |

The directory appears only when everything succeeded (it is written as
`.obvia-backup-....partial` first). Deleted companies (their database is
dropped) and self-hosted companies (their database runs elsewhere; back it
up there) are listed under `skipped`.

### Consistency

Each database is dumped from an exported snapshot (`pg_export_snapshot`,
`pg_dump --snapshot`), and the counts and checksums of the manifest are read
in that same snapshot. Each dump is therefore internally consistent and the
manifest describes exactly what it holds, even while the server keeps
working; no downtime is needed.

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
   manifest (migrations, row count and checksum of every table, sequences),
   and the scratch database dropped again.

It ends with `backup good` or lists every problem and exits with an error.
`--files-only` does only step 1 (no database needed, e.g. on the off-site
copy). Run `verify` on the server that holds the data or on a separate
PostgreSQL server; it never touches the instance's own databases.

## Restoring

Into an empty PostgreSQL server (after a loss, or onto a new server):

    obvia_cli backup restore /var/backups/obvia/obvia-backup-20261223T020000Z

1. Checks the files against the manifest, and that this Obvia version knows
   every migration of the backup (else: use the version of the manifest or
   newer).
2. Refuses if the main database (the name in the configuration) or a
   company database exists already, and changes nothing. `--overwrite`
   drops and replaces them.
3. Creates the main database and restores it; for each company creates the
   login role with the password from the restored main database (or sets
   that password if the role exists), grants it to the configured user,
   creates the database owned by it and restores it as that role.
4. Compares every restored database with the manifest, the companies
   through their own login, as the server connects. A difference is an
   error; the databases are left as restored for inspection.
5. Reports companies whose stored host and port (`tenants.db_host`,
   `db_port`) differ from the configured server. If the server must reach
   them at the configured address, give `--repoint-tenants`.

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

A cron line that backs up, verifies and keeps 14 days (example):

    15 2 * * * cd /opt/obvia && ./obvia_cli backup create --dir /var/backups/obvia \
      && ./obvia_cli backup verify "$(ls -d /var/backups/obvia/obvia-backup-* | tail -1)" \
      && find /var/backups/obvia -maxdepth 1 -name 'obvia-backup-*' -mtime +14 -exec rm -rf {} +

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
5. Write down the date, the backup used, how long it took and what went
   wrong; remove the drill server.

## The restore test

`backup::db_tests::backup_and_restore_on_a_database` runs in
`backend/testing/db_tests.sh`, so CI runs it on every push. On a scratch
PostgreSQL server it

- builds an instance: a main database with a user who has two-factor login
  (secret encrypted with a configured key) and two companies, each with its
  own login role and database, final sales invoices, purchase invoices with
  attachments (300 KB and smaller), and in one company a closed VAT return
  with its settlement entry;
- backs up and checks the manifest (companies, files, migrations, rows);
- verifies the backup (scratch restore and comparison), and finds a damaged
  copy (one byte changed) by its sha256; restore refuses the damaged copy;
- checks that restore refuses to overwrite existing databases;
- drops the databases and the company roles (the loss), restores, and
  compares with the manifest;
- starts the server state on the restored data (migrations, one pool per
  company through the restored roles), compares the trial balance, invoices,
  VAT returns and attachments (bytes against their sha256) with those before
  the backup, logs in through the API with password and second factor,
  opens a company and reads its VAT returns;
- shows that another two-factor key cannot open the restored secret;
- shows that a change after the restore is found by the comparison;
- restores a second time with `--overwrite` over the existing databases and
  roles.

It does not cover: the HTTP server process and the frontend (the API
router is called directly); self-hosted companies; a restore onto another
PostgreSQL major version; the off-site copy and its encryption; the cron
job and its alerting; a backup taken while users are working (the snapshot
guarantees are PostgreSQL's). The restore drill covers the rest.

## Replaced scripts

`operations/db/backup.sh` and `restore.sh` (upstream) dump the whole
cluster with `pg_dumpall` into one SQL file, without a manifest or
verification. They still work for a cluster used only by Obvia, but
`obvia_cli backup` is the supported way: it checks what it restores.
