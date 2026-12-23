# Contributing to This Project

Thank you for your interest in contributing! Your help is greatly appreciated. Before you start, please read and follow these guidelines to ensure a smooth contribution process.

## How to Contribute

1. **Feature Requests & Ideas**
    - If you have ideas for new features or improvements, please [open an issue](../../issues) or start a discussion.
    - Ideas and feature requests are welcome.

2. **Reporting Bugs**
    - Please [open an issue](../../issues) describing the bug, how to reproduce it, and any relevant details.

3. **Submitting Code**

    **Before submitting code:**
    - Please ensure your code follows the project’s coding standards and passes all tests.

    **Steps:**
    1. Fork the repository.
    2. Create a new branch for your fix or feature.
    3. Make your changes and write clear, descriptive commit messages.
    4. Ensure all tests pass and add new tests as appropriate.
    5. **Sign off your commits (see DCO section below).**
    6. Submit a pull request (PR) to the main repository.

    **Branches:**
    - `main` holds only finished work.
    - A country pack that is not complete lives on its own branch
      `land-<cc>` (ISO code, lower case) and is merged into `main` once it is
      complete (`"complete": true` in its `pack.json`, with the declarations
      the law asks for). The branches in progress are listed in
      [countries/README.md](countries/README.md), "Country packs in progress".

4. **Code Review**
    - All pull requests are reviewed before merging.
    - Please respond to feedback and make requested changes promptly.

## Developer Certificate of Origin (DCO)

All contributions to this repository must comply with the Developer Certificate of Origin (DCO). This is a simple statement that you, the contributor, have the legal right to submit your work under the project's license.

### What is the DCO?

The DCO is a declaration you make by adding a `Signed-off-by` line to your commit messages. This certifies that you wrote the code or otherwise have the right to submit it.

The full text of the DCO is available in the [DCO](./DCO) file in this repository, or at [developercertificate.org](https://developercertificate.org/).

### How to Sign Off Your Commits

You must add a `Signed-off-by` line to each commit message. This can be done automatically by using the `-s` flag with `git commit`:

```
git commit -s -m "docs: Your commit message"
```

This will add something like this to your commit message:

```
Signed-off-by: Your Name <your.email@example.com>
```

**Pull requests with unsigned commits will not be merged.**

### How to format the commit messages

All commits **MUST** use the [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/#specification) specification.

**Pull requests with commits not formatted properly will not be merged.**

## Attribution

All contributors will be listed in [CONTRIBUTORS.md](./CONTRIBUTORS.md). If you have contributed and your name is missing, feel free to open a pull request to add yourself.
Do not forget to include or update the AGPL license header at the top of the files you created or modified!

## Questions

If you have any questions, feel free to open an issue or contact the maintainer at kapcsolat@kovacsdavid.dev.

---

Thank you for helping make this project better!

## Additional rules in this fork

This repository is a fork of [kovacsdavid/obvia](https://github.com/kovacsdavid/obvia)
(see [GOVERNANCE.md](./GOVERNANCE.md)). The rules above apply unchanged: DCO
sign-off and Conventional Commits on every commit. In addition:

### Tests and golden files

- Run the checks in [AGENTS.md](./AGENTS.md) before a pull request. A change
  in behaviour comes with a test. CI runs the same checks plus the database
  tests; [docs/ci.md](./docs/ci.md) says how to run those locally.
- A database rule (trigger, constraint) gets a case in the SQL script of its
  area in `backend/testing/sql/`.
- The golden files in `backend/testing/golden/` record the exact output
  (PDF text, UBL, Intervat XML, listings, Belcotax, XBRL). Never rewrite them
  to make a test pass. Rewrite them (`OBVIA_UPDATE_GOLDEN=1`) only when the
  output is meant to change, in a commit of its own whose message says why;
  see `backend/testing/golden/README.md`.

### Country packs

Legal rules live in `countries/` as dated data. How to change a rule or add a
country is in [countries/README.md](./countries/README.md); the design is in
`docs/country-pack.md`. A law change is a new entry with `valid_from`, never
an edit of the old one, plus a test with a document before and after the
date. You can also send the data (rates, chart of accounts, legal mentions,
forms) in an issue and the maintainers build the pack.

### A source for every legal rule

Every legal rule (rate, threshold, grid, mention, account, deadline) names
its source: the act and article, and a link to the official text. In data
this is the `source` field; in a design document a "Sources" table. A fact
that is not yet checked is marked "to verify" and is not used in code until
it is.

### No legal conformity claims without validation

Do not write that Obvia or a part of it is "compliant", "certified",
"approved" or "conform" (in code, screens, documentation, pull requests or
release notes) unless the output was validated with the official validator
or test environment of the authority concerned, and the documentation says
which one, which version and when. Without that, describe what the code does
and how it was tested.

### Upstream files and migrations

- Keep changes to files that come from upstream as small as possible, in
  commits of their own; see [docs/upstream-strategy.md](./docs/upstream-strategy.md).
- A new migration gets its real creation time as version
  (`sqlx migrate add -r <name>`), never an earlier or future date. A
  migration is never edited once it is on `main`.

### Third-party material

Data or code from another source is added only with its licence respected
and an entry in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md). Odoo
Community and OCA may be read as a functional reference; no file is copied
from them, and Odoo Enterprise is not used at all (`docs/adr/0013-odoo-as-functional-reference-only.md`).

### Security

Report vulnerabilities privately as described in [SECURITY.md](./SECURITY.md),
not in a public issue.
