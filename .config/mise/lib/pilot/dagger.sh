#!/usr/bin/env bash
set -euo pipefail

# Run the selected suite on the engine named by DAGGER_ENGINE, with the nonce
# that identifies this workflow run attempt. Plain progress goes to stdout.
cd "$MISE_PROJECT_ROOT"
nonce="$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
if [[ $PILOT_SUITE == coverage ]]; then
  "$RUNNER_TEMP/dagger" -W .config api call --progress=plain \
    -o rsworkspace/lcov.info coverage --nonce "$nonce"
else
  "$RUNNER_TEMP/dagger" -W .config api call --progress=plain test --nonce "$nonce"
fi
