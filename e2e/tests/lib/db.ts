// The two things the suite cannot do through the screens, done in the main
// database: a new account waits for approval during the closed beta, and an
// invitation is only mailed (mail is off in the E2E run).
import { execFileSync } from "node:child_process";

function env(name: string, fallback: string): string {
    return process.env[name] ?? fallback;
}

/** One SQL statement on the main database; the first column of the result. */
export function sql(statement: string): string {
    return execFileSync(
        "psql",
        [
            "-X",
            "-At",
            "-v",
            "ON_ERROR_STOP=1",
            "-h",
            env("E2E_PG_HOST", "127.0.0.1"),
            "-p",
            env("E2E_PG_PORT", "5434"),
            "-U",
            env("E2E_PG_USER", "obvia"),
            "-d",
            env("E2E_MAIN_DB", "obvia_e2e_main"),
            "-c",
            statement,
        ],
        {
            env: { ...process.env, PGPASSWORD: env("E2E_PG_PASSWORD", "obvia") },
        },
    )
        .toString()
        .trim();
}

/** A literal for SQL; the suite only passes its own made-up values. */
function literal(value: string): string {
    return `'${value.replaceAll("'", "''")}'`;
}

/** The token of the verification mail of a new account. */
export function verificationToken(email: string): string {
    return sql(
        `SELECT id FROM email_verifications WHERE user_id = ` +
            `(SELECT id FROM users WHERE email = ${literal(email)})`,
    );
}

/** What the operator does in the closed beta: approve the account. */
export function approveAccount(email: string): void {
    sql(`UPDATE users SET status = 'active' WHERE email = ${literal(email)}`);
}

/** Gives the open invitation of an address a token the suite knows. */
export function setInvitationToken(email: string, token: string): void {
    sql(
        `UPDATE invitations SET token_hash = sha256(convert_to(${literal(token)}, 'UTF8')) ` +
            `WHERE email = ${literal(email)} AND accepted_at IS NULL`,
    );
}
