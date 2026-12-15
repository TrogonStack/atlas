# Run the Dagger pilot

Use the optional **Dagger pilot** workflow to compare a persistent Dagger
engine with Cargo and a restored Rust cache on the same Linux runner pool.
Each job runs two suites as a matrix: `test` runs the workspace under
nextest, and `coverage` runs it again with LLVM instrumentation and
produces LCOV. Measuring them separately shows what coverage adds. Required
CI stays independent.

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
`PILOT_SUITE=test bash .config/mise/lib/pilot/baseline.sh` (or `coverage`)
instead of the matching task.

The coverage task removes stale profiles with
`cargo llvm-cov clean --profraw-only` and runs `cargo llvm-cov nextest
--no-clean`. Without `--no-clean`, cargo-llvm-cov cleans workspace
artifacts and rebuilds every workspace crate on each run. Both arms use
this task, so the comparison stays fair.

Install Dagger CLI `v1.0.0-beta.32` and confirm the version and selected
engine with `dagger version`. With no engine override the CLI starts the
matching engine through Docker.

```sh
dagger -W .config api call test --nonce "$(date +%s)"
dagger -W .config api call -o rsworkspace/lcov.info coverage --nonce "$(date +%s)"
```

The workspace config and lockfile live in `.config/`, so every command
needs `-W .config`; Dagger does not look in subdirectories. Run from the
repository root so `-o` paths resolve there. `dagger -W .config call test`
is the compatibility spelling. The module uses Dagger's native Dang SDK to
bind services and cache volumes without compiling or committing a
generated SDK client. Its container installs a checksummed mise and runs
the baseline's `mise install` and `mise run pilot:*` commands, so both
arms take the Rust and tool versions from `mise.toml`. Both functions take
an optional `--nonce`. Nothing else in the test container's inputs varies
per run: service passwords are fixed test values. Dagger keys
`withDirectory` and `withExec` on content, so an unchanged source tree and
an identical nonce reuse the cached test execution, even in a later
session on a persistent engine. A function result is never cached for a
host workspace, but the exec cache applies. A non-empty, new nonce forces
a fresh execution. Failed executions are not cached. Without a nonce, an
unchanged tree is served from the cache.

## Use the persistent engine

Only run trusted revisions from a machine on the private cluster network.
The TCP endpoint has no authentication. Never forward it or send credentials.
The workflow runs on pushes to the default branch and on manual dispatch,
never on pull requests, so fork code never reaches the engine.

```sh
DAGGER_ENGINE=tcp://dagger-engine.dagger-engine.svc.cluster.local:1234 \
  dagger -W .config api call --progress=plain -o rsworkspace/lcov.info coverage \
  --nonce "$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
```

The test container connects to NATS and SpiceDB through
`TROGON_ATLAS_TEST_NATS_URL` and `TROGON_ATLAS_TEST_SPICEDB_URL`.
Use disposable services for each run. Tests create many JetStream buckets
and write relationships. Separate services cover default store names,
authenticated NATS, artifact publication, RustFS and outages. Each outage
test signals its own wrapper to kill NATS. No Docker socket is mounted.

Size the engine like one runner pod. The baseline arm gets 4 cores for the
runner and 2 for the Docker sidecar, so the engine must offer the same 6
cores in total. Its memory must cover the test services, which are NATS
instances, SpiceDB and RustFS. A smaller engine penalizes Dagger and a
larger one favors it. The dagger matrix sets `max-parallel: 1` so the two
suites never share the engine at once.

## Shard the test suite

The baseline splits the test suite into four nextest partitions, each on
its own runner, as sharded CI would. Each shard builds the whole workspace
from the shared target snapshot and runs a quarter of the tests. Set
`PILOT_PARTITION` (for example `hash:1/4`) to run one shard of
`mise run pilot:test` locally.

The dagger arm runs `PILOT_SHARDS` partitions at once inside the one
engine, each with `PILOT_SHARD_THREADS` test threads and its own services.

```sh
dagger -W .config api call -o shards test-shards --count 2 --threads 3 --nonce "$(date +%s)"
```

Each shard directory holds `test.log` and `exit-code`. The shards share
the target volume, and Cargo's lock lets one build while the others wait.
Each shard needs its own SpiceDB, because the `spicedb` test group
serializes those tests only inside one nextest process. Inside one engine,
shards share its CPUs, so they help only while the engine has idle cores.

The compared interval for the sharded baseline is the slowest shard's. A
shard reports the tests other shards own as skipped. The dagger summary
merges its shards' results into one test inventory.

## Evaluate a run

Compare the slowest **pilot / baseline (test hash:k/4)** shard with
**pilot / dagger (test)**, and **pilot / baseline (coverage)** with
**pilot / dagger (coverage)**, on the same revisions.
Use the compared interval in each step summary for the decision. It runs
from checkout to the end of the first suite run, so it leaves out the
dagger job's cached rerun and the report step. Do not compare job
durations, which include that rerun. Use the other summary lines to
diagnose setup, compilation, test execution and coverage costs. Dagger's
cached and executed counts describe CLI operations.

Each dagger job runs the suite twice. The first run passes the nonce
`$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT`, so it executes fresh against warm
cache volumes. That is the measured execution. The rerun step repeats the
call with the same nonce and records its duration and cached and executed
counts separately. It shows the cost of an identical-input rerun served
from the exec cache, not a comparable test run. Both arms run nextest with
the `pilot` profile, which runs four tests at a time and stops a hung test
after ten minutes, reporting it as timed out. Compare the test inventory
digests to check that the same tests had the same outcomes. Treat an
incomplete inventory as inconclusive.

The coverage task clears only old profiles and keeps the workspace
artifacts. Cargo rebuilds a changed crate on its own, and stale profiles
cannot leak into the report. Both arms build without debuginfo. The dagger
arm keeps dependencies, workspace crates and linked test binaries in the
engine's persistent target volume. The baseline arm restores cargo home
and its suite's target from the runner's sticky disks, per-node snapshots
cloned with reflinks, so nothing is uploaded or downloaded. The first job
for a key on a node starts empty and seeds the snapshot. Later jobs on
that node restore it, and only default-branch jobs replace it, so a
manual run on another branch never overwrites it. The step summary shows
whether each disk was restored. A full target is about 33 GiB, 31 of it
linked test binaries, and the hook skips any snapshot over 20 GiB
without a message.
The baseline therefore deletes the test binaries before the job ends,
keeps the compiled dependencies and workspace libraries, and compiles and
links every test target again on every run. Rustc keeps no intermediate
output for a test target, so the binary is the only artifact to reuse.
That rebuild is a real cost of the baseline, not a measurement artifact.
Checkout also gives every source file a new mtime, which Cargo reads as
a change. The job records the tracked files' blob IDs in the target, and
the next restore gives every file with the same blob ID an old mtime, so
only changed files rebuild. A cancelled job empties its target, and the
hook skips an empty directory, so a partial target never seeds a node.
GitHub Actions cache could not hold the baseline either: the target was
about 7 GB compressed per suite, and the repository's 10 GB cache was
already full, so every save failed after a long upload.

Group fresh-cache runs separately from incremental runs after a Rust edit.
Use fresh isolated caches for cold samples. Never clear a shared engine.
Require all of the following before proposing a change to required CI.

- Incremental Dagger p50 is at most 80% of baseline p50.
- Test selection and outcomes match 100%, including ignored tests.
- Cold Dagger wall time is at most 110% of the cold baseline.
- Repeated runs of the same revision show no added flakiness.
