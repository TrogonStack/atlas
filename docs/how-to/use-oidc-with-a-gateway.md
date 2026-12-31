# Authenticate Atlas callers through an OIDC gateway

Use this setup when the gateway handles browser sign-in and Atlas must
identify the person behind each request. Studio remains read-only. CLI
and MCP clients can use access tokens issued for Atlas directly.

If Studio will handle browser sign-in itself, configure the issuer and
principal mappings below, then follow [Sign in directly through Studio](#sign-in-directly-through-studio).

## Configure the issuer

Register a dedicated OIDC client for Studio on the gateway. Use the
authorization code flow with PKCE, an exact HTTPS callback URL, and a
refreshable session. Register an API client if direct callers need one.

Give the server credentials for the issuer's [RFC 7662 introspection
endpoint](https://www.rfc-editor.org/rfc/rfc7662). It must support HTTP
Basic client authentication. Confirm that an active access token returns
`iss`, `sub`, `aud`, and `exp`. Record the expected issuer and the audiences
reserved for Atlas. Some providers use the issuing client ID as the
audience. Allow only clients dedicated to Atlas in that case.

## Bind people to Atlas principals

Set `TROGON_ATLAS_AUTH_TOKENS_FILE` to a registry like the following.
Replace the example identifiers with values from your provider. Take
`oidc_subject` from the verified access token's introspection response.
Choose a stable principal name. Never reassign it to another person because
the name appears in the change history.

```toml
[oidc]
issuer = "https://identity.example.org"
introspection_endpoint = "https://identity.example.org/introspect"
client_id = "atlas-introspection"
client_secret_file = "introspection-client-secret"
audiences = { atlas-studio = "reader", atlas-api = "writer" }

[principals.alex]
oidc_subject = "user-71"
role = "writer"
parent = "shop"
namespaces = ["orders"]

[principals.jordan]
oidc_subject = "user-83"
role = "reader"
parent = "shop"

[principals.studio-probe]
role = "reader"
token_files = ["probe-key"]
```

Mount the secret files next to the registry. The server resolves relative
paths from that directory. In the umbrella chart, set
`server.auth.tokensFile.existingSecret` to a Secret containing the registry
and its referenced files. Mount only the probe key in Studio through
`studio.auth.token.existingSecret` and `studio.auth.token.key`.

Each audience sets a maximum role. Atlas uses the least privileged role
among the principal and all matching audiences. The example lets Alex
write orders with an API access token. Alex's Studio access token stays
read-only even if presented directly to gRPC.

The registry accepts one issuer. Each subject maps to one principal with
the usual [role, namespace and ownership rules](../explanation/authorization.md).
Omitting `parent` gives access across owners. A namespace list restricts
writes only. Keep separate principals for [API keys](issue-an-api-key.md)
and for each automation identity. The registry rejects a subject with an
API key on the same principal.

Atlas checks local API keys first. With subject bindings configured, it
sends every other well-formed bearer to the trusted introspection endpoint.
Use HTTPS for both URLs. HTTP is limited to local tests with numeric
loopback addresses on both URLs. The server rejects inactive, expired,
premature, wrong-issuer, wrong-audience and unmapped tokens. It also
rejects delegated tokens with an `act` claim because a single author
cannot represent both parties. A provider outage denies the request.

## Route Studio and API traffic

1. Protect the whole Studio origin, including `/api/*` and the change
   stream. Permit only the gateway to reach Studio. Use TLS between
   services. Keep NATS private.
1. At the gateway, discard caller-supplied identity headers and replace
   the incoming Authorization header with one bearer access token from
   the authenticated session. Keep ID tokens and session cookies at the
   gateway. In Envoy Gateway, enable `spec.oidc.forwardAccessToken` in
   the route's SecurityPolicy. Keep `passThroughAuthHeader` disabled.
   Retain the gateway's normal dashboard access checks.
1. Set `studio.auth.passthrough=true` or
   `TROGON_ATLAS_AUTH_PASSTHROUGH=true`. The bridge uses the probe key
   only for server information and readiness. It forwards the caller's
   token on model requests and change polls. A shared proxy can hit the
   default limit of four simultaneous streams per source IP. Size
   `TROGON_ATLAS_STUDIO_SSE_MAX_PER_IP` for that deployment.
1. Route gRPC and `/mcp` separately from browser login. Preserve the
   caller's access token. Add the MCP gateway hostname to
   `server.mcp.allowedHosts`. Configure clients to supply and renew their
   own token. The CLI reads `TROGON_ATLAS_AUTH_TOKEN` and MCP uses the
   Authorization bearer header.

## Sign in directly through Studio

Use this option when the Rust Studio server owns the browser session.
Atlas Server still introspects access tokens and enforces its principal
registry, namespace permissions and audience limits.

1. Register a dedicated Studio client with the issuer. Enable authorization
   code flow with PKCE S256. Use an exact HTTPS redirect URI with path
   `/auth/callback` and no query. Reserve a reader audience for Studio.
1. Expose the Studio server on that HTTPS origin. Terminate TLS at the
   ingress, forward cookies unchanged, and keep the callback query out of
   access logs. Do not inject an Authorization header.
1. Set `TROGON_ATLAS_GRPC` to an HTTPS endpoint for Atlas Server. In Helm,
   use `config.grpcUrl` in the standalone chart or `studio.config.grpcUrl`
   in the umbrella chart. TLS at the browser ingress protects only the
   browser connection. If a separate transport such as a strict mTLS mesh
   already protects the entire gRPC hop, you can use HTTP with
   `TROGON_ATLAS_STUDIO_GRPC_EXTERNALLY_SECURED=true` or the corresponding
   Helm setting `config.grpcExternallySecured=true`. Verify the mesh policy
   before enabling this option. The flag does not encrypt traffic.
1. Configure the Studio process with `TROGON_ATLAS_STUDIO_OIDC_ISSUER`,
   `TROGON_ATLAS_STUDIO_OIDC_CLIENT_ID` and
   `TROGON_ATLAS_STUDIO_OIDC_REDIRECT_URI`. For a confidential client,
   set `TROGON_ATLAS_STUDIO_OIDC_CLIENT_SECRET_FILE` to the mounted client
   secret file. Studio uses HTTP Basic at the token endpoint when this file
   is configured. Otherwise it uses public client authentication.
1. Set `TROGON_ATLAS_STUDIO_OIDC_SCOPES` if the issuer requires additional
   scopes for Atlas access. Use space-separated scopes including `openid`,
   the default. To enable automatic renewal, configure the provider to issue
   refresh tokens and return `expires_in`. If your provider requires
   `offline_access`, add it to the scopes and configure consent as required.
   Studio enables passthrough and the SSE change feed
   automatically. Keep the reader probe key for server information and
   readiness.
1. To show people's names in Studio, request the scopes that carry the
   `name`, `preferred_username` and `email` claims, usually `profile` and
   `email`. Studio shows initials unless you set
   `TROGON_ATLAS_STUDIO_OIDC_AVATAR_URL` to an HTTPS picture URL containing
   `{preferred_username}`.
1. Open a Studio board in a fresh browser session and sign in. Verify that
   the browser returns to the original path and query. Confirm the mapped
   principal on Atlas Server and verify that a request to a protected API
   route without the session cookie returns HTTP 401.

Studio keeps pending logins, access tokens and refresh tokens in process
memory. Use one replica or sticky routing throughout login and the session.
The browser receives opaque Secure, HttpOnly, SameSite=Lax cookies. Sign-in
attempts expire after five minutes. Rate-limit requests to the sign-in
route and unauthenticated page loads at the ingress to protect the shared
pool of 4,096 login attempts.

When the issuer supplies a refresh token and access token lifetime, Studio
renews the grant on the first request or live-update poll in the last 20%
of that lifetime, at most 30 seconds before expiry. An idle tab renews on
its next request. Tabs sharing a session use one exchange and the latest
rotated refresh token. The issuer controls renewal. Studio sets no
absolute deadline by default and uses a browser session cookie. If the
initial token response lacks a refresh token or `expires_in`, Studio
uses the earlier of ID token expiry and any advertised access token expiry.
Each successful refresh must include `expires_in` so Studio can schedule
the next renewal. If the issuer returns HTTP 429 or a server error after
access expires, Studio keeps the grant for retry. API requests receive
HTTP 503 until renewal succeeds. Open live streams signal a temporary
error so the browser can reconnect without discarding the session.

Leave `TROGON_ATLAS_STUDIO_OIDC_MAX_SESSION_SECONDS` unset to follow
issuer policy. To enforce a shorter local session, set it to a positive
number of seconds from sign-in. An empty value is invalid. Omit the
variable entirely to disable the limit. Renewal never moves this deadline.
Studio holds up to 4,096 sessions per process. When the cache is full,
a new sign-in replaces the least recently used session.

To verify renewal, use a short access token lifetime and open a board in
two tabs. Confirm that live updates continue past expiry and that the
issuer records one refresh exchange for both tabs. Verify the same Atlas
principal before and after renewal.

Choose **Sign in again** after session expiry, a rejected refresh or a
restart. To end the local session, open the account menu on
**Overview** and choose **Sign out**.
This sends a same-origin `POST /auth/logout`. The issuer's own sign-in
session remains active.

By default Studio starts signing in as soon as a page opens without a
session. An issuer that still remembers the person signs them straight
back in, so reloading after **Sign out** undoes it. Set
`TROGON_ATLAS_STUDIO_OIDC_AUTO_LOGIN=false`, or `auth.oidc.autoLogin: false`
in Helm, to show a **Sign in** page and wait instead.

## Accept API tokens beside browser sign-in

By default, a Studio that owns browser sign-in refuses every request with an
`Authorization` header. To serve people and API clients from one Studio, set
`TROGON_ATLAS_STUDIO_API_TOKENS=true`, or `auth.oidc.apiTokens: true` in the
Studio chart.

Each request to a protected `/api` route then uses exactly one credential:

- With an `Authorization` header, only that header counts. Studio forwards the
  token to Atlas Server, which verifies it and resolves its principal. It can be
  an API key or an access token that Atlas Server accepts.
- An unusable header or a rejected token returns HTTP 401. Routes under
  `/api/rpc` return gRPC status `UNAUTHENTICATED` (16) with HTTP 200 instead, so
  check `grpc-status` there. Studio never falls back to the browser session sent
  with the request.
- Without the header, the browser session works as before.

`/api/info` is public. It ignores the `Authorization` header, so do not use it to
check a token.

Pages and the routes under `/auth/` belong to browser sign-in and do not accept
API tokens. Keep the ingress from adding an `Authorization` header, including
HTTP Basic, because every browser request would then be refused.

To check both methods, sign in with the browser, then call the same Studio with
a token:

```sh
curl -H "Authorization: Bearer $TROGON_ATLAS_AUTH_TOKEN" \
  https://studio.example.org/api/overview
```

## Verify attribution

1. Sign in as different people and check that each sees the expected
   namespaces. Confirm the authenticated RPC log has the mapped principal,
   issuer, subject and RPC name. This event records authentication before
   authorization. It does not prove a successful write.
1. Call `WhoAmI` or the MCP tool `who_am_i` with each person's credential.
   Write different test entities as authorized writers and inspect
   `GetChangeset` for the expected author, RPC, affected entities and time.
   Confirm that a reader cannot write. See
   [changeset coverage and recovery limits](../explanation/changesets.md).
1. Revoke one credential. Its next RPC must fail while the other caller
   retains access. Atlas introspects every access token on each RPC.
   A running gRPC stream authenticates at open. Studio checks again on
   each poll and reconnects through the gateway when a token expires.
1. Verify a request without a bearer cannot impersonate a user through
   `X-Forwarded-User` or an author header. Check the gateway refresh path
   across token expiry. Never log credentials, cookies or token responses.
