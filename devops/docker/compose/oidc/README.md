# Verify Studio sign-in locally

Run this test from the repository root with Docker Compose, Git, Bash,
Python 3.11 or later, grpcurl, Node.js, pnpm and Google Chrome installed.
The browser runs headlessly on the host using Studio's Playwright dependency.
Keep loopback ports 38443, 38444 and 38445 free.

```sh
mise exec -- pnpm --dir tsworkspace install --frozen-lockfile
bash devops/docker/compose/oidc/build.sh
mise exec -- python3 -u devops/docker/compose/oidc/run.py
```

The build uses the committed Server, Studio and protobuf sources at HEAD.
Rebuild after changing revisions. The runner uses the local fixture files
in this directory. It creates the Compose project `atlas-oidc-local` and
removes the containers, network and temporary volumes when the test exits.
The built images remain available for the next run.

To check that an active session survives the one-hour boundary, run
the longer test on a machine that will stay awake.

```sh
TEST_DURATION_SECONDS=3660 mise exec -- python3 -u devops/docker/compose/oidc/run.py
```

## Expected results

- Atlas identifies Alice as a writer and Bob as a reader through
  `WhoAmI`. Only Alice can create a branch. Atlas rejects a valid token
  for an unmapped subject. These checks use a test-only direct grant
  on a separate API client.
- Anonymous Studio reads return HTTP 401. Chrome signs in through
  Keycloak with S256 PKCE and returns to the requested URL. The browser
  receives a Secure, HttpOnly, SameSite=Lax session cookie.
- One Studio accepts an API token with no browser session. Beside Alice's
  session, Bob's token works, and an unmapped token or an unusable
  Authorization header returns HTTP 401 without falling back to her session.
- Two tabs read the protected overview while one change stream stays open.
  Keycloak access tokens expire after 20 seconds and refresh tokens rotate
  with reuse disabled. The proxy records only grant categories and HTTP
  status codes. The default 45-second run requires at least two renewals.
- Signing out clears the Studio cookie, denies reads in both tabs and closes
  the original stream. The test covers local Studio logout, not global
  Keycloak single sign-out.

## Test boundaries

The fixture uses disposable credentials and an isolated NATS JetStream
store. Keep it on a trusted development machine. Docker administrators can
inspect container environments. Avoid dumping Compose configuration or
container environments into logs.

The proxy terminates HTTPS for Studio and Keycloak. The runner verifies
both endpoints using an ephemeral CA. Chrome permits the test certificate
in an isolated context restricted to the two local origins. The Server
test image additionally enables native CA roots for introspection. The
fixture does not install certificates on the host.

Studio reaches Atlas over plaintext loopback inside the shared container
network namespace. The direct gRPC test port is bound to host loopback.
This setup does not exercise deployed ingress, production TLS between
services, or a remote issuer.
