# 0020. An MCP server on the keys and routes of API version 1

| | |
|---|---|
| Status | accepted |
| Date | 26 Dec 2026 |
| Decided by | owner, 26 Dec 2026 (point 11 of the plan; decision 34) |

## Context

Point 11 of the plan: AI assistants should work with a company's data
through the Model Context Protocol (MCP), with the same rights as the API
of point 9 (ADR 0018, decision 32), never more. `access-control.md` already
required that an MCP server has no path around the permission checks, that
every tool declares its permission and that the tool list is filtered by
the rights.

The specification read on 26 Dec 2026 (modelcontextprotocol.io):

- the current revision, **2026-07-28**, is stateless: no `initialize`, no
  session, no `ping`; every request carries its protocol version and
  client capabilities in `_meta` and in the headers `MCP-Protocol-Version`,
  `Mcp-Method` and `Mcp-Name`, which must agree with the body;
  `server/discover` is mandatory; results carry `resultType`, lists carry
  `ttlMs` and `cacheScope`; errors -32020 (header mismatch), -32021
  (missing client capability), -32022 (unsupported version);
- the earlier revisions (2025-11-25, 2025-06-18, 2025-03-26) keep the
  `initialize` handshake and are what most clients send today; a server
  may serve both;
- the transport for a remote server is Streamable HTTP: POST of JSON-RPC
  messages, answered with JSON or a stream; the server must validate
  `Origin` (DNS rebinding);
- for authorization the specification describes OAuth 2.1 (the server as
  protected resource).

Options seen:

1. **The official Rust SDK `rmcp`** (3.17.0, 22 Dec 2026, Apache-2.0). It
   brings the protocol types, a Streamable HTTP service for axum and
   macros that declare tools as Rust functions. Its support of the
   2026-07-28 revision could not be verified for this decision. Its tools
   are declared at compile time, its HTTP service keeps sessions by
   default, and its auth helpers are for OAuth.
2. **Own code**, in one crate: the JSON-RPC envelope, the handful of
   methods needed (`server/discover`, `initialize`, `ping`, `tools/list`,
   `tools/call`) and the transport rules.
3. An assistant acting **as a person**, with the user's login token: the
   rights of that person, and a second kind of principal for MCP.

## Decision

Option 2, on the keys of the integrations (not option 3).

- **Endpoint** `/mcp` (and `/mcp/`) in the same process, Streamable HTTP
  without sessions: one POST, one JSON answer; GET and DELETE 405. Both
  eras are served statelessly: 2026-07-28 with its `_meta` and header
  checks, and the three earlier revisions with `initialize` and `ping`.
  The batches that 2025-03-26 requires servers to accept are served in
  that revision only (at most 20 messages, each through every check), so
  its clients keep working; `subscriptions/listen` of 2026-07-28 is
  acknowledged with no notification types and closed at once, in one
  short stream (the server sends no notifications).
- **Auth**: the API key of an integration, through the same key layer as
  `/api/v1` (`integrations::keys::resolve`: company, revoke, expiry, IP
  allowlist, inactive integration, rate limit). A login token is refused.
  No OAuth now (`docs/mcp.md`, "Why API keys"); it can be added later as a
  token issuer mapped to the same grant.
- **Tools** are the operations of version 1, generated at start-up from
  the OpenAPI document of version 1 (one tool per operation, the request
  schema as input schema, annotations from the method and path). A tool
  call is dispatched **in process through the router of version 1**, with
  the key's claims marked as coming through MCP (`Channel::Mcp`): the
  route's permission layer, module gate, forbidden areas, idempotency
  layer and handler decide, exactly as for an API request. The tool list
  is filtered by the same check, but the list is not the guard.
- **Per integration** the bedrijfsbeheerder turns MCP on, and separately
  the write tools (both off by default; write tools only with MCP on). A
  write tool call always carries an idempotency key (the client's, or one
  made by the server) and is audited (`mcp_tool_call`); refusals are the
  usual `denied` entries with `"channel": "mcp"`.
- **Results** as structured content plus a short text, marked as
  untrusted data; lists paged and cut at a size cap.
- **Code**: crate `obvia-mcp` behind the feature `mcp` (in `full`), app
  `mcp` (on by default, needs `integrations`). No new dependency.

Why not `rmcp`: the tools here are not Rust functions but the operations
of version 1, known at run time from the OpenAPI document; the dispatch
is a request to the existing router; auth is the existing key layer; and
the server must be stateless for the current revision while answering the
handshake of the earlier ones. The SDK would bring its own tool registry,
session handling and auth around code that does none of those, plus a
dependency tree to follow (ADR 0017, `security.md`, "Supply chain"). The
protocol part kept here is small (one module of envelope, version and
error handling, unit-tested) and follows the specification text. If a
later need (resources, streams, sampling) makes the protocol part large,
moving to `rmcp` stays possible: the tools and the dispatch do not depend
on it.

Why not as a person: an integration is already a principal with roles,
scopes, expiry, allowlist, revoke and audit, managed by the
bedrijfsbeheerder; a person's token would give the assistant every right
of that person, including routes outside version 1.

## Consequences

- An assistant can never do more than the key on `/api/v1`: the same
  route decides. The application test compares, for every standard role,
  key scope set, inactive app and write setting, the tools shown with the
  route checks, and a refused tool call with the same request to
  `/api/v1`.
- A new operation in version 1 is a new tool without code in the crate;
  a breaking change of version 1 is a breaking change of the tools (the
  same rules, ADR 0018).
- Only tools: no resources, prompts, notifications of a changed list,
  sampling or elicitation. The only stream is the closed subscription (no
  operation reports progress).
- The protocol code is ours to keep up with new revisions of MCP: an
  unknown revision is refused with -32022 and the list of those served.
- Prompt injection through data written by people stays possible; the
  measures are the key's rights, write tools off by default, the marking
  of results, the annotations and the audit (`docs/mcp.md`).

## Sources

- Model Context Protocol specification, revisions 2026-07-28 (base
  protocol, transports, tools, lifecycle) and 2025-06-18 / 2025-11-25
  (lifecycle, Streamable HTTP, authorization), modelcontextprotocol.io,
  read 26 Dec 2026.
- `rmcp` 3.17.0 (github.com/modelcontextprotocol/rust-sdk, Apache-2.0),
  read for the evaluation; no code copied.
- ADR 0017 (modular build), ADR 0018 (public API version 1), decision 32
  and decision 34 (approved by the owner, 26 Dec 2026) in `access-control.md`, `docs/mcp.md`.
