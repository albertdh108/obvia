# 0005. Money as decimal, never float

| | |
|---|---|
| Status | accepted |
| Date | 29 Nov 2026 |
| Decided by | builder, confirmed in review (section 3) |

## Context

Binary floating point cannot represent most decimal amounts exactly; sums of
invoice lines and VAT would drift by cents. Some upstream modules use `f64`
for prices and rates.

## Decision

- SQL: `numeric` with fixed scale (amounts `numeric(15,2)`, unit prices
  `numeric(15,4)`).
- Server: `BigDecimal` with explicit rounding to cents, half away from zero,
  as described in `docs/invoicing.md`.
- API: amounts travel as text (`"1234.50"`).
- Screens: integer cents (`frontend/src/lib/amount.ts`) or `bigint`.
- New code never uses `f64`/`number` arithmetic for money.

## Consequences

- The fork's modules are decimal-safe end to end.
- The upstream `f64` value objects remain (`docs/architecture.md`, Money);
  replacing them is backlog item 9 and a candidate for upstream.
- JSON numbers keep their decimals only because `serde_json`'s
  `arbitrary_precision` is enabled through `bigdecimal`; making that explicit
  is backlog item 8.

## Sources

Commit `c9f566af` ("money with two decimals", 29 Nov 2026), `8804e1fe`;
`docs/invoicing.md`, Calculation.
