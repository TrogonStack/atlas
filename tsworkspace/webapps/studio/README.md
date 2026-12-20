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
- **Export HTML**: saves the open board as one HTML file that opens from
  disk with no backend. The file is a snapshot: it shows when and where it
  was taken and does not update. It holds only the board's read responses
  and the runtime from `build:snapshot`. In dev, the server builds that
  runtime when you export.
- Run `pnpm run build:review` to build the offline board viewer in
  `dist/review`. The Atlas CLI uses it to
  [share an Event Model on a GitHub pull request](../../../docs/how-to/publish-a-pr-assessment.md)
  with changes highlighted across a baseline and a proposed revision.

## Feature Preview

Open **Feature Preview** from **Overview** or from a model's **More actions**
menu. Select a feature and turn its switch on. All previews start off. Each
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
snapshots do not include the 3D views.

## Architecture

The browser cannot speak tonic gRPC, so `server/index.mjs` is a thin Node
bridge: it loads the canonical proto directly from
`../../../proto/trogonatlas/api/v1alpha1/service.proto` with `@grpc/grpc-js` and exposes
JSON endpoints over `/api/`. Every route is read-only: Studio is an
observation surface, and agents make every change through the CLI or MCP.
The bridge forwards only read RPCs. It should hold a `reader` key so the
server enforces that policy for the credential too. The Vite dev server proxies `/api` to it. See [`server/README.md`](./server/README.md) for the
full route table and authentication documentation.

## Run

```bash
# backend: NATS + trogon-atlas-server, see ../../../devops/docker/compose/dev/README.md

npm install
cd webapps/studio

# bridge (terminal 1)
TROGON_ATLAS_GRPC=http://127.0.0.1:50069 TROGON_ATLAS_AUTH_TOKEN=... npm run dev:api

# web (terminal 2)
npm run dev:web   # http://localhost:5179
```

| Env | Default | Purpose |
| --- | --- | --- |
| `TROGON_ATLAS_GRPC` | `http://127.0.0.1:50069` | gRPC endpoint (`https://` enables TLS) |
| `TROGON_ATLAS_AUTH_TOKEN` | unset | bearer token matching the server, from a `reader` principal |
| `PORT` | `8787` | bridge listen port |
