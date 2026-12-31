# Event Model Studio

A visual board for `trogonatlas.api.v1alpha1.AtlasService`: the classic
Event Modeling layout (personas and wireframes on top, the
command/read-model timeline in the middle, one event-stream lane per
swimlane below), rendered live from the gRPC store.

- **Canvas**: `@xyflow/react` board with sticky-note semantics: events
  (amber), commands (blue), read models (green), automation (violet),
  UIs (white), personas (yellow). Columns follow storyboard slice order;
  edges are derived from slices (persona → UI → command → events,
  events → read model → UI, read models → processor → command).
- **Inspector**: entity doc, fields, and slice membership.
- **Search**: server-side Tantivy search.
- Open **Vocabulary explorer** from Overview or Glossary to match a domain
  description to standard RDF terms, review scores and recommendations,
  and download a discovery report or a selection. See the
  [vocabulary guide](../../../docs/how-to/explore-standard-vocabularies.md).
- **Live**: polls the change feed and refreshes the board when the model
  changes.
- Choose **More actions** → **Export HTML** to save an interactive board
  that opens from disk without a server. Select a card or connection to
  inspect it. Open **Snapshot** for the model ID, branch, capture time and
  any complete YAML manifests. The file includes the board, captured
  validation findings and the runtime from `build:snapshot`. In development,
  the server builds that runtime when you export.
- Run `pnpm run build:review` to build the offline board viewer in
  `dist/review`. The Atlas CLI uses it to
  [share an Event Model on a GitHub pull request](../../../docs/how-to/publish-a-pr-assessment.md)
  with changes highlighted across a baseline and a proposed revision.

## Feature Preview

Open **Feature Preview** from **Account**, the **Atlas Studio** menu if you
use an API key, or a model's **More actions** menu. Select a feature and
turn its switch on. All previews start off. Each
preference applies immediately and is saved in your browser for Studio at the
same address.

Turn on **Vocabulary explorer** to open it from **Overview** or **Glossary**.
See [Explore standard vocabularies for a domain](../../../docs/how-to/explore-standard-vocabularies.md)
for search, reports and export.

**Lane mesh**, **Stream towers** and **State machine** show their model tabs
with fictional example data in the dialog. In the 3D previews, drag to rotate,
right-drag to pan, or scroll to zoom.

Lane mesh appears when the model has slices. Stream towers appears when a
swimlane holds events. State machine appears when a swimlane declares
transitions. Disabling the current view returns to the Board. Saved HTML
snapshots exclude experimental views.

## Architecture

Studio runs separately from Atlas Server. React renders the board in the browser.
The [Axum server](../../../rsworkspace/crates/trogon-atlas-studio/src/main.rs)
serves the Vite build, manages optional OIDC sessions and exposes read-only JSON
and change-stream routes. Its Tonic client uses the Atlas protobuf descriptors
compiled into the binary. Atlas Server enforces permissions on each call.
Agents use the CLI, MCP or gRPC directly.

See the [Studio server reference](./server/README.md) for authentication,
routes and deployment settings.

## Run

Start [Atlas Server and NATS](../../../devops/docker/compose/dev/README.md).
From the repository root, install the frontend dependencies and run Studio.

```sh
mise exec -- pnpm --dir tsworkspace install --frozen-lockfile
mise exec -- pnpm --dir tsworkspace/webapps/studio dev
```

Open <http://127.0.0.1:5179>. Vite proxies `/api` and `/auth` to Axum on
port 8787. For native sign-in use the built Studio origin behind HTTPS,
so Axum serves the session-aware HTML.

## Package the frontend with the server

Build the frontend first. Cargo embeds the resulting assets when you enable
the `embed` feature. Run the resulting binary independently of Node.js.

```sh
mise exec -- pnpm --dir tsworkspace/webapps/studio build
mise exec -- cargo build --manifest-path rsworkspace/Cargo.toml --release --locked -p trogon-atlas-studio --features embed
```

| Env | Default | Purpose |
| --- | --- | --- |
| `TROGON_ATLAS_GRPC` | `http://127.0.0.1:50069` | gRPC endpoint (`https://` enables TLS) |
| `TROGON_ATLAS_AUTH_TOKEN` | unset | bearer token matching the server, from a `reader` principal |
| `PORT` | `8787` | bridge listen port |
