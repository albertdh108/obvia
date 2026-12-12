# 0003. Translation: Hungarian text as key, language per request

| | |
|---|---|
| Status | accepted |
| Date | 29 Nov 2026 |
| Decided by | owner (section 1, translation) |

## Context

Upstream Obvia is written in Hungarian only: screens, server messages, PDFs
and e-mails. The fork needs Dutch, French and English, without rewriting
every upstream module and while upstream keeps changing its Hungarian texts.

## Decision

- Screens: react-i18next with one file per language
  (`frontend/src/i18n/locales/{hu,en,nl,fr}.ts`); the Hungarian file defines
  the keys; a test refuses hard-coded text in components.
- Server: the Hungarian text is its own key in a catalog
  (`backend/src/common/i18n/catalog.rs`), so upstream code keeps its
  Hungarian strings. The language comes from `Accept-Language` per request;
  a middleware translates messages in JSON responses; PDFs get their labels
  as typst input.
- Documents use the customer's language, else the company's, else Dutch.

## Consequences

- Hungarian behaviour is unchanged; upstream code merges with little change
  on the server.
- Every upstream screen was edited, which is the largest source of merge
  conflicts (`docs/upstream-strategy.md`).
- A changed Hungarian text on the server loses its translation silently; a
  coverage test is in the backlog (`docs/risks-and-roadmap.md`, item 10).

## Sources

Commits `fa190b70`, `ca6f2808`, `a0fba840` (29 Nov 2026);
`backend/src/common/i18n/mod.rs`; `docs/invoicing.md` decision 2.
