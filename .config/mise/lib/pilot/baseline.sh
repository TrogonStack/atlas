#!/usr/bin/env bash
set -euo pipefail

# The runner talks to a sidecar. Copy the config through the Docker API
# because a bind mount would resolve the path on the daemon.
support=rsworkspace/crates/trogon-atlas-testsupport
containers=()
cleanup() {
  if (("${#containers[@]}")); then
    docker rm -f "${containers[@]}" >/dev/null
  fi
}
trap cleanup EXIT

nats=$(docker create -p 127.0.0.1::4222 nats:2.10.14-alpine -c /etc/atlas.conf)
containers+=("$nats")
docker cp "$support/nats-server.conf" "$nats:/etc/atlas.conf"
docker start "$nats" >/dev/null
spicedb=$(docker run -d -p 127.0.0.1::50051 authzed/spicedb:v1.53.0 \
  serve --grpc-preshared-key "trogon-atlas-test-key" --skip-release-check)
containers+=("$spicedb")
endpoint() {
  local address
  address=$(docker port "$1" "$2/tcp")
  for _ in {1..60}; do
    if (exec 3<>"/dev/tcp/127.0.0.1/${address##*:}") 2>/dev/null; then
      echo "$address"
      return
    fi
    sleep 1
  done
  echo "Service failed to start on port $2" >&2
  return 1
}
TROGON_ATLAS_TEST_NATS_URL="nats://$(endpoint "$nats" 4222)"
TROGON_ATLAS_TEST_SPICEDB_URL="http://$(endpoint "$spicedb" 50051)"
export TROGON_ATLAS_TEST_NATS_URL TROGON_ATLAS_TEST_SPICEDB_URL
mise run "pilot:$PILOT_SUITE"
