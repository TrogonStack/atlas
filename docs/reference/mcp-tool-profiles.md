# MCP tool profiles

A tool profile narrows the tools an MCP session is offered and may call to
the ones a task needs. Profiles never grant access. When the server advertises
`who_am_i`, a session sees the tools its caller's role permits intersected
with the tools its profile admits. Without `who_am_i`, `tools/list` cannot
apply a role filter and uses only the profile, while the server still
authorizes every call. The
[MCP tool reference](mcp-tools.md) lists the profiles that admit each tool.

## Profiles

Each tool's policy row names its area:

| Area | Holds |
| --- | --- |
| discovery | Who the caller is, its namespaces, the entity kinds, their schemas and types, and the status of an operation. |
| entity | Reading, writing, checking and exporting entities of any kind. |
| event model | Projections and the changesets to read them at, scenarios, model validation, information flow and single-model export. |
| glossary | Terms: sources, review, usage checks and field bindings. |
| decision | Decision logs, decisions and their documents. |
| model | The rest of the model: protobuf and batch access, changesets, responsibility, design graphs, artifacts and type libraries. |
| branch, source, administration | Branches, source runs, and bulk or cross-namespace operations. |

Its registry annotations give its effect: read, write or destructive. A
profile is a rule over area and effect, so a new tool joins the profiles its
row and annotations imply. Below, "any model area" means entity, event model,
glossary, decision or model.

| Profile | Admits |
| --- | --- |
| `authoring` | Reads in discovery, branch and any model area; non-destructive writes in branch and any model area. |
| `repair` | Everything `authoring` admits, plus destructive model and branch writes such as deleting an entity, a batch mutation or merging the branch a repair was validated on. |
| `review` | Reads in discovery, branch and any model area. |
| `source-integration` | Every source tool, plus reads in discovery and any model area. |
| `read-only` | Every read outside administration. |
| `event-modeling` | What `authoring` admits in discovery, entity, branch and event model. |
| `glossary` | What `authoring` admits in discovery, entity, branch and glossary. |
| `decisions` | What `authoring` admits in discovery, entity, branch and decision. |

The last three are focused profiles. Each offers about a quarter of the
registry, and a crate test caps its size, because an agent chooses better
from a short list. Prefer one when a session has a single subject, and
`authoring` when it crosses subjects.

A focused profile limits tools, not entity kinds: `put_entity_json` and
`apply_manifests` still write any kind the caller's role permits. A reader
key under a focused profile sees only its reads.

Administration tools (`delete_by_query`, `delete_namespace`, `move_namespace`,
`protect_entity`, `unprotect_entity`) belong to no profile. They are offered
only to a session that runs without one.

## Selecting a profile

| Source | Name | Scope |
| --- | --- | --- |
| Server flag | `--mcp-profile <profile>` | Every session on the server. |
| Environment | `TROGON_ATLAS_MCP_PROFILE` | Every session on the server, when the flag is unset. |
| Request header | `x-trogon-atlas-profile: <profile>` | The request that carries it, when the server sets no profile. |

Without any of these, a session runs without a profile. A server that
advertises `who_am_i` offers every tool the caller's role permits. A server
without `who_am_i` lists every tool because it cannot learn the role; the
backend still authorizes each call.

Default chosen for review: selection precedence is flag, then environment,
then header. A header that names a different profile than the server's is
refused instead of ignored, so a client never runs with more tools than it
asked for without noticing. A header that names the server's own profile is
accepted.

Default chosen for review: an unknown profile name is an error. The server
refuses to start, and a request naming one is refused, rather than falling
back to every tool.

## Enforcement

- `tools/list` applies the profile filter and, when the server advertises
  `who_am_i`, intersects it with the caller's role. Without `who_am_i`, it
  applies no role filter.
- `tools/call` refuses a tool outside the profile with `invalid_params`,
  whether or not the session listed it. The backend authorizes every call
  independently of the listing and profile checks.
- `initialize` reports the active profile in its `_meta` under
  `trogon-atlas/tool-profile` and in a closing line of its instructions.
  A session without a profile carries neither.
- `prompts/list` returns only the task prompts whose every named tool the
  session is offered, and `prompts/get` refuses a prompt that names a tool
  outside the profile. The
  [MCP tool reference](mcp-tools.md#task-prompts) lists each prompt's
  tools and profiles.
