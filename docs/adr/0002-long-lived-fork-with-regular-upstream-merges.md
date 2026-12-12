# 0002. Long-lived fork with regular upstream merges

| | |
|---|---|
| Status | accepted |
| Date | 4 Dec 2026 |
| Decided by | owner |

## Context

The fork adds translation, accounting, sales, purchases, bank, Peppol and
Belgian declarations to Obvia. A proposal to bring this into upstream
(kovacsdavid/obvia#170) was answered on 30 Nov 2026: upstream has no capacity
for international operations and accounting now, and suggested keeping the
changes in a fork, with bug reports welcome as issues.

## Decision

The work stays in the fork `albertdh108/obvia`. Upstream changes are merged
regularly (decision 4 of `european-standard.md`). The country-pack design is
proposed upstream once phase A works (decision 3); until then nothing
depends on upstream taking any of it.

## Consequences

- The fork carries the merge cost; `docs/upstream-strategy.md` sets the rules
  that keep it small.
- Changes to upstream files stay minimal and separate, so they can be
  offered upstream later.
- Bugs in upstream code found in the fork are reported upstream as issues
  (as #169 was).

## Sources

`docs/european-standard.md` (decisions of 4 Dec 2026);
kovacsdavid/obvia#169 and #170.
