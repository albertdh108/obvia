# Governance

How decisions are made in this fork of Obvia. Kept light on purpose: it
grows when more people take part.

## The project

This repository (`albertdh108/obvia`) is a fork of
[kovacsdavid/obvia](https://github.com/kovacsdavid/obvia), under the same
licence (AGPL-3.0). Upstream has its own maintainer and decides about its own
repository; this document covers the fork only. How the fork stays close to
upstream is in [docs/upstream-strategy.md](docs/upstream-strategy.md).

## Roles

| Role | Who | Can |
|---|---|---|
| Contributor | anyone who sends an issue, data or a pull request | propose changes; see [CONTRIBUTING.md](CONTRIBUTING.md) |
| Module maintainer | named per module below | review and merge changes in that module; keep its design document current |
| Country-pack maintainer | named per pack below | review and merge changes in `countries/<cc>/` and `backend/src/countries/<cc>/`; vouch for the sources of its rules |
| Project maintainer | named below | everything above, releases, ADRs, appointing maintainers |

A maintainer is appointed by the project maintainers after sustained,
reviewed contributions to the area, and steps down by saying so. A pull
request is merged after review by a maintainer of the area other than its
author, once there is more than one; until then the project maintainer
reviews alone.

### Maintainers

| Area | Maintainer |
|---|---|
| Project | albertdh108 |
| Upstream modules (`manager/`, the 17 upstream folders in `tenant/`) | follow upstream; changes in the fork as small as possible (`docs/upstream-strategy.md`) |
| Accounting core, sales, purchases, bank, Peppol, year end | albertdh108 |
| Translation (`common/i18n`, `frontend/src/i18n`) | albertdh108 |

| Country pack | Maintainer | State |
|---|---|---|
| EU level (`countries/eu`) | albertdh108 | shared data |
| BE | albertdh108 | complete |
| HU | vacant (behaviour taken from upstream) | complete |
| NL, DE, FR | vacant | documentation only |

A country pack needs a maintainer with knowledge of that country's rules
before it is marked `complete`, together with a review by a local accountant
or tax adviser (`docs/risks-and-roadmap.md`, phases D and F).

## Decisions

| Kind | How |
|---|---|
| Day-to-day change | pull request and review |
| Decision that binds other modules or packs, or is hard to undo (data model, money, numbering, licences, country rules as data, ...) | an ADR in [docs/adr/](docs/adr/README.md), proposed in a pull request; accepted by the project maintainers |
| Larger change (a new module, a new country, a new phase) | an RFC: a design document in `docs/` with its open questions, discussed in a pull request or an issue labelled `rfc`, then ADRs for its decisions |
| Legal rule | as a day-to-day change, but only with its source (CONTRIBUTING.md) |

Disagreement is settled by discussion; if that fails, the project
maintainers decide and record the reasons in the ADR.

## Releases

- Releases are tagged from `main`. A release is made when a phase or a
  coherent part of one is finished and its acceptance criteria hold
  (`docs/risks-and-roadmap.md`).
- The release notes list new migrations, changed golden files and why,
  upstream merges since the last release, and per legal output how it was
  validated (validator, version, date). No legal conformity is claimed
  beyond that.
- Before a release: all tests, the database tests and trigger scripts, the
  official validators listed in `docs/architecture.md`, and an upgrade of a
  copy of an existing database.

## Service providers

Anyone may offer services around Obvia: hosting, support, implementation,
training, development of modules or country packs. No provider has
exclusivity or a special status, and several are welcome.

- A provider that runs a modified Obvia for users over a network offers those
  users the source of that version, as section 13 of the AGPL-3.0 requires.
- A provider does not present its offer as official or endorsed by the
  project, nor claim legal conformity beyond what the release notes state.
- Work paid by a client is contributed under the same rules as any other
  contribution; a maintainer who works for a provider says so when reviewing
  that provider's changes.

## Later

If the number of maintainers or providers grows, the project may move to a
foundation or a similar neutral body that holds the name and the
infrastructure. That is an option, not a requirement, and would be decided
in an ADR.
