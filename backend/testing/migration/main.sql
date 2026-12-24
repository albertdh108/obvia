-- Sample data of the main database, in the schema of the release the
-- migration job starts from (v0.37.0-beta, docs/ci.md, "Migration").
-- Made up: the user, the company, the addresses. The password hash is the
-- Argon2id hash of the made-up password Proef-Wachtwoord-2027!.
--
-- psql variables: tenant_db, tenant_user, tenant_password, db_host, db_port.

INSERT INTO users (id, email, password_hash, first_name, last_name, status, locale,
                   email_verified_at, timezone)
VALUES ('0190aaaa-0000-7000-8000-000000000001', 'mia.claes@example.com',
        '$argon2id$v=19$m=19456,t=2,p=1$M1XDorGHQccMvn8/33untw$oFlBGkoG2CQtMxByZLnLTy7Lg3eWY7OsD5E50u2YOcM',
        'Mia', 'Claes', 'active', 'nl-BE', now() - interval '200 days', 'Europe/Brussels');

-- The company database password as the release stored it: plain text.
INSERT INTO tenants (id, name, is_self_hosted, db_host, db_port, db_name, db_user,
                     db_password, db_max_pool_size, db_ssl_mode, created_by)
VALUES ('0190aaaa-0000-7000-8000-000000000002', 'Klaproos Proef BV', false,
        :'db_host', :db_port, :'tenant_db', :'tenant_user', :'tenant_password', 5, 'disable',
        '0190aaaa-0000-7000-8000-000000000001');

INSERT INTO user_tenants (user_id, tenant_id, status, role, last_activated)
VALUES ('0190aaaa-0000-7000-8000-000000000001', '0190aaaa-0000-7000-8000-000000000002',
        'active', 'owner', now() - interval '1 day');
