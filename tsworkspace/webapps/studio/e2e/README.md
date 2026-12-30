# Playwright e2e

## Why this suite exists

294 vitest (jsdom) tests were green while the app was broken in a real
browser: a stale in-tab ES module of `shared/safe-namespace.mjs` threw
`doesn't provide an export named 'isSafeBranchName'` at runtime. jsdom
never instantiates a real browser module registry and never reloads a
page, so no amount of unit-test coverage under vitest can catch this bug
class. This suite exists specifically to catch it: `smoke.spec.ts`'s first
test fails on *any* console error at page load, which is exactly the
symptom this class of bug produces.

Run with `pnpm test:e2e`. It is **not** part of `pnpm test`: keep the unit
gate fast; run e2e separately (locally or as its own CI job).

## Harness design

Run `mise exec -- pnpm test:e2e` from `tsworkspace/webapps/studio` with
Chromium installed through Playwright. The launcher needs Rust and Buf to
build the Studio server. The first build can take several minutes.

`fixtures/build-studio.mjs` obtains the executable path from Cargo's build
output. Both the hermetic suite and the native specs launch the same Axum
binary. The native specs connect it to a running Atlas fixture.

For the hermetic suite, `fixtures/run-e2e-stack.mjs` starts a loopback
gRPC server using the checked-in proto definitions. It sets
`TROGON_ATLAS_GRPC` to the assigned address and starts Axum on port 8787
and Vite on port 5179. A browser request passes through Vite's proxy and
the Rust bridge to the fixture. This exercises protobuf serialization,
the read-only HTTP routes and browser loading without external storage.
`overview-to-board.spec.ts` also checks navigation using browser route mocks.

One environment quirk found while wiring this up: spawning `vite`
directly (not through a shell/npm script) on this machine binds Vite's
default `localhost` host to the IPv6 loopback only, which the bridge and
Playwright's `baseURL` (both `127.0.0.1`) can't reach. The launcher passes
`--host 127.0.0.1` explicitly to avoid this.

### Fixture data

`fixtures/fake-grpc-server.mjs` serves one `EventModel` (`shop/order-service`,
one `Event` member) and one branch (`e2e/smoke-fixture`) with a
single-entry diff (`STATUS_CHANGED`, one conflicting field) so the
conflict drawer has something to render. The bridge itself never exposes
a create-branch HTTP route: `CreateBranch`/`ListBranches`/`DeleteBranch`
are exempt from branch-context resolution and the bridge only proxies the
read side (`GET /api/branches`, `GET /api/branch-diff`), so "a branch
created via the bridge API" in practice means the fixture backend already
has one when the bridge asks for the list, standing in for a branch a
human or CI job created out-of-band before the suite runs.

## Specs

- `smoke.spec.ts` (the real-stack suite):
  - (a) Overview loads with zero console errors.
  - (b) a model board URL (`/em/<ns>/<slug>`) loads and its sticky renders.
  - (c) `?branch=` renders the BranchBar chip + read-only-preview hint.
  - (d) the branch picker lists the fixture branch and switches to/from it.
  - (e) the conflict drawer opens from the Review button and shows the
    fixture's diff entry.
- `export-html.spec.ts`: Export HTML downloads a board, and the saved file
  renders from `file://` with every network request refused and holds only
  the board's read responses.
- `overview-to-board.spec.ts`: the original browser-route-mocked navigation
  check (Overview → board). Kept as-is: cheap, still a valid regression check
  for the click-through, complementary to the real-stack suite above.

## The `shared/safe-namespace.mjs` serving path (structural fix investigation)

Investigated whether the stale-module bug points at something structurally
wrong in how `shared/safe-namespace.mjs` is served, and concluded **no
code change is warranted**:

- The client already imports it through Vite's module graph like any other
  source file: `src/components/Inspector.tsx`, `src/components/
  ModelShell.tsx`, and `src/lib/branch.ts` all `import ... from
  '../../shared/safe-namespace.mjs'` with a plain relative path. `shared/`
  sits inside the Vite project root (no custom `root`, no `publicDir`, no
  `server.fs` restriction in `vite.config.ts`), so Vite transforms and
  HMR-versions this file exactly like anything under `src/`; it is not
  served as a loose static file and does not bypass Vite's graph.
- Axum serves the production Vite assets with the module bundled into
  JavaScript. The Rust bridge validates namespaces and branches itself.
