# trogon-atlas-studio Helm chart

Deploys the read-only Studio UI. The standalone Axum server serves the
embedded Vite build and forwards reads to trogon-atlas-server over gRPC.

Installed on its own, every value below drops the `studio.` prefix it would
carry under the `trogon-atlas` umbrella chart; `studio.auth.token.value`
here is just `auth.token.value`.

## Quick start

```bash
helm install trogon-atlas-studio oci://ghcr.io/trogonstack/charts/atlas/trogon-atlas-studio \
  --version <chart-version> \
  --set server.host=trogon-atlas-server \
  --set auth.token.value=change-me
```

## Versions

This chart is published to `oci://ghcr.io/trogonstack/charts/atlas`. Its
version changes only when the chart changes and is independent of the Atlas
version; release-please proposes each bump from the conventional commits that
touch the chart. A release publishes the `version` committed in `Chart.yaml`
once the default image exists, and never replaces a published version.

Every push to `main` also publishes a dev build as `0.0.0-sha-<commit>`, with
its images pinned to the same commit.

The committed `appVersion` is the default image tag. Set `image.tag` or
`image.digest` to run another image.

## Pointing at the server

`server.host` (default `""`) names the trogon-atlas-server Service to talk
to. Left empty, the chart assumes a server installed under the same release
name convention, one `-server` away from this release: a standalone studio
release named `s` talks to `http://s-trogon-atlas-server:50069`, matching
what an umbrella install's `server` alias would produce for a server
release also named `s`. `server.port` (default `50069`) overrides the
port, and `config.grpcUrl` overrides the whole URL for anything that does
not fit the naming convention (a server in another namespace, TLS, etc).

## Authentication

`auth.token.value` or `auth.token.existingSecret` sets the bearer token
studio uses when calling the server. Studio is observation only: the
bridge refuses every write itself, and a `reader` principal's key makes
the server refuse the same key again if it is ever sent there directly.
Unlike the single-chart version of this chart, there is no implicit
fallback to the server's own shared token Secret: a subchart cannot see a
sibling subchart's values, so that lookup cannot be reconstructed from
here. If you want studio to share the server's token, point
`auth.token.existingSecret` at the same Secret the server's
`auth.token.existingSecret` or `auth.tokensFile.existingSecret` uses.

`auth.passthrough` (default `false`) forwards each caller's own bearer
token to the server instead of the bridge's. Off, every upstream call is
made as one principal, so every browser sees the same namespaces whatever
key it holds; on, the server scopes each person by their own key. Turn
this on for any deployment with more than one user.

When the server is reachable anonymously (`auth.insecureAllowAnonymous=true`
on trogon-atlas-server), studio needs no token and this chart renders
without one.

### Native browser sign-in

Configure a Studio client and a reader principal as described in the
[OIDC guide](../../../../docs/how-to/use-oidc-with-a-gateway.md#sign-in-directly-through-studio).
Supply the following values to the standalone chart, or nest them under
`studio` in the umbrella chart.

```yaml
config:
  grpcUrl: https://atlas.example.org:50069
auth:
  token:
    existingSecret: atlas-studio-probe
  oidc:
    issuer: https://issuer.example.org
    clientId: atlas-studio
    redirectUri: https://studio.example.org/auth/callback
    existingSecret: atlas-studio-oidc
    key: client-secret
```

Studio forwards access tokens to Atlas. Browser HTTPS ends at the ingress,
so secure the gRPC connection separately. Set `config.grpcUrl` to an HTTPS
endpoint whose hostname matches a certificate trusted by the Studio
client's WebPKI roots. The chart rejects the default HTTP connection for
native OIDC.

If a service mesh enforces authenticated encryption between Studio and
Atlas, set `config.grpcExternallySecured: true` and retain the default
service address. This setting asserts that protection already exists.
It does not enable TLS. With the umbrella chart, use
`studio.config.grpcUrl` or `studio.config.grpcExternallySecured`.

Use a public client by omitting `auth.oidc.existingSecret` and `auth.oidc.key`.
For a confidential client the selected Secret key is mounted read-only.
Set `auth.oidc.scopes` to a space-separated list including `openid` if
the provider requires additional scopes. Leave `auth.oidc.maxSessionSeconds`
unset to let the issuer control renewal. Set a positive integer only to
impose an absolute time limit in seconds from sign-in.

Studio shows who is signed in from the `name`, `preferred_username` and `email`
claims, which most issuers send only for the `profile` and `email` scopes. To
show pictures instead of initials, set `auth.oidc.avatarUrl` to an HTTPS URL
containing `{preferred_username}`, such as
`https://avatars.githubusercontent.com/{preferred_username}` for GitHub logins.
Browsers request pictures from that host directly.

Opening Studio without a session starts signing in right away. Set
`auth.oidc.autoLogin: false` to show a **Sign in** page and wait, so that
**Sign out** also holds after a reload.

Set `auth.oidc.apiTokens: true` to let API clients use the same Studio with
`Authorization: Bearer`. It is off by default. See
[Accept API tokens beside browser sign-in](../../../../docs/how-to/use-oidc-with-a-gateway.md#accept-api-tokens-beside-browser-sign-in).

Studio uses each signed-in user's access token automatically. The reader key
remains available for server information and health checks. Serve the entire
Studio origin over HTTPS. Keep one replica or configure sticky routing for the
full session, including the login callback. Signing in again is required after
a pod restart.

## The realtime feed follows the credential

Studio can watch the entity bucket over a NATS WebSocket for live updates,
and that listener admits every browser on one identical grant covering
every namespace. So the bridge offers it only when nothing on the
deployment is scoped: the server runs with `insecureAllowAnonymous` and
studio has no `auth.token` configured. Any other configuration gives
studio a credential, and it routes the feed through its own change stream
instead. That stream is authorized per caller only when `auth.passthrough`
is also `true`; otherwise every upstream call uses the bridge's one
principal, same as the gRPC calls above. `config.natsWsUrl` is the
browser-reachable WebSocket URL for that anonymous path.
`config.natsWsAuthToken` closes the listener but is never handed to a
browser, so setting it forces that same per-caller routing rather than
enabling the WebSocket. The cost of the change-stream path is a poll
instead of a push.

## Ingress

`ingress.enabled=true` fronts the studio Service with an Ingress; set
`ingress.hosts` and, for TLS, `ingress.tls`. Without it, `NOTES.txt`
prints a `kubectl port-forward` command instead.

Browsers reach studio through that edge, so its one port is named `public`
on the container and the Service, and the Ingress routes to it by that
name. It serves HTTP/1.1.

## Probes

The probes are `httpGet` requests to `/-/readiness` and `/-/liveness` on
the `public` port, which the bridge answers ahead of auth and rate
limiting. Readiness reads the result of a background `GetServerInfo` call
the bridge makes every 10 seconds with its own credential, so it tracks
whether the server answers without each probe calling it, and goes not
ready as soon as shutdown begins. Liveness depends on nothing upstream, so
a server outage takes studio out of the Service without restarting it.
On SIGTERM or Ctrl+C the server allows up to 10 seconds for requests to
finish before it exits, including when a client stalls during an upload.
The startup probe uses `/-/liveness`. Add `?verbose` to either path to
list each check.

## Upgrading from 0.x

1.0.0 renames the port from `http` to `public`, on the container and the
Service, and the value `server.grpcPort` to `server.port`. Update any
Ingress, NetworkPolicy, or Gateway route of your own that names the port,
and move a `server.grpcPort` override to `server.port`. The probes move
from `/api/info` and TCP checks to `/-/readiness` and `/-/liveness`.

## Notable values

| Value | Default | Purpose |
|---|---|---|
| `global.imageRegistry` | `ghcr.io/trogonstack` | prepended to image repositories |
| `image.repository` | `images/atlas/trogon-atlas-studio` | studio image |
| `image.digest` | `""` | pins the image by digest, appended to the tag as `@<digest>` |
| `server.host` | `""` | server Service name; empty derives `<release>-trogon-atlas-server` |
| `server.port` | `50069` | the server Service's `private` port |
| `config.grpcUrl` | `""` | full override of the derived server URL |
| `config.grpcExternallySecured` | `false` | permit native OIDC over HTTP when the gRPC connection has external transport protection |
| `auth.token.value` | `""` | bearer token sent to the server as `TROGON_ATLAS_AUTH_TOKEN` |
| `auth.token.existingSecret` | `""` | read that token from an existing Secret instead |
| `auth.passthrough` | `false` | forward each caller's own bearer token instead of the bridge's |
| `auth.oidc.apiTokens` | unset | also accept API tokens on a Studio with native browser sign-in |
| `config.natsWsUrl` | `""` | browser-reachable NATS WebSocket URL for the realtime feed; used only under `insecureAllowAnonymous` |
| `config.natsWsAuthToken.value` | `""` | credential closing that listener; forces the per-caller change-stream path instead of enabling it |
| `ingress.enabled` | `false` | front the Service with an Ingress |
| `ingress.hosts` | `[]` | Ingress hostnames |
| `ingress.tls` | `[]` | Ingress TLS blocks |

See `values.yaml` for the full list.
