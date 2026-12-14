# Run the Dagger pilot

Use the optional **Dagger pilot** workflow to compare a persistent Dagger
engine with Cargo and a restored Rust cache on the same Linux runner pool.
Both jobs run the workspace once under nextest with LLVM coverage and
produce LCOV. Required CI stays independent.

## Run locally

Start Docker. From the repository root, install the pinned baseline tools
and choose the test or coverage task.

```sh
mise install rust buf cargo-nextest github:taiki-e/cargo-llvm-cov
mise run pilot:test
mise run pilot:coverage
```

With no service URLs set, tests start their own containers. To reproduce
the baseline job's shared NATS and SpiceDB setup locally, run
`bash .config/mise/lib/pilot/baseline.sh` instead of the coverage task.

Install Dagger CLI `v1.0.0-beta.32` and confirm the version and selected
engine with `dagger version`. With no engine override the CLI starts the
matching engine through Docker.

```sh
dagger -W .config api call test
dagger -W .config api call -o rsworkspace/lcov.info coverage
```

The workspace config and lockfile live in `.config/`, so every command
needs `-W .config`; Dagger does not look in subdirectories. Run from the
repository root so `-o` paths resolve there. `dagger -W .config call test`
is the compatibility spelling. The module uses Dagger's native Dang SDK to
bind services and cache volumes without compiling or committing a
generated SDK client. It takes the Rust and tool versions from
`mise.toml`. Each invocation runs the tests again, even for unchanged
source.

## Use the persistent engine

Only run trusted revisions from a machine on the private cluster network.
The TCP endpoint has no authentication. Never forward it or send credentials.
Both jobs skip fork pull requests.

```sh
DAGGER_ENGINE=tcp://dagger-engine.dagger-engine.svc.cluster.local:1234 \
  dagger -W .config api call --progress=plain -o rsworkspace/lcov.info coverage
```

The test container connects to NATS and SpiceDB through
`TROGON_ATLAS_TEST_NATS_URL` and `TROGON_ATLAS_TEST_SPICEDB_URL`.
Use disposable services for each run. Tests create many JetStream buckets
and write relationships. Separate services cover default store names,
authenticated NATS, artifact publication, RustFS and outages. Each outage
test signals its own wrapper to kill NATS. No Docker socket is mounted.

## Evaluate a run

Compare **pilot / baseline** and **pilot / dagger** on the same revisions.
Use job durations for the decision and the step summaries to diagnose
setup, compilation, test execution and coverage costs. Dagger's cached
and executed counts describe CLI operations. Compare the test inventory
digests to check that the same tests had the same outcomes. Treat an
incomplete inventory as inconclusive.

The pinned cargo-llvm-cov cleans workspace packages and old profiles
before measurement. The caches retain dependencies. This avoids including
obsolete binaries or coverage data from an earlier revision.

Group fresh-cache runs separately from incremental runs after a Rust edit.
Use fresh isolated caches for cold samples. Never clear a shared engine.
Require all of the following before proposing a change to required CI.

- Incremental Dagger p50 is at most 80% of baseline p50.
- Test selection and outcomes match 100%, including ignored tests.
- Cold Dagger wall time is at most 110% of the cold baseline.
- Repeated runs of the same revision show no added flakiness.
