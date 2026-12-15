#!/usr/bin/env bash
set -euo pipefail

# Run the selected suite on the engine named by DAGGER_ENGINE, with the nonce
# that identifies this workflow run attempt. Plain progress goes to stdout.
# PILOT_SHARDS splits the test suite into that many concurrent shards.
cd "$MISE_PROJECT_ROOT"
nonce="$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
if [[ $PILOT_SUITE == coverage ]]; then
  "$RUNNER_TEMP/dagger" -W .config api call --progress=plain \
    -o rsworkspace/lcov.info coverage --nonce "$nonce"
elif [[ -n ${PILOT_SHARDS:-} ]]; then
  out="$RUNNER_TEMP/shards"
  rm -rf "$out"
  "$RUNNER_TEMP/dagger" -W .config api call --progress=plain -o "$out" test-shards \
    --nonce "$nonce" --count "$PILOT_SHARDS" --threads "${PILOT_SHARD_THREADS:-3}"
  status=0
  for dir in "$out"/shard-*; do
    shard=${dir##*/}
    echo "::group::$shard"
    cat "$dir/test.log"
    echo "::endgroup::"
    code=$(<"$dir/exit-code")
    echo "$shard exited with $code"
    [[ $code == 0 ]] || status=1
  done
  exit "$status"
else
  "$RUNNER_TEMP/dagger" -W .config api call --progress=plain test --nonce "$nonce"
fi
