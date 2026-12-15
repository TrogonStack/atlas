#!/bin/sh
set -eu

nats-server -c /etc/atlas.conf &
server=$!
# Only the owning test connects to the control port. Keep the service
# container alive so the engine leaves the failed backend unreachable.
nc -l -p 4223 </dev/null >/dev/null
kill -KILL "$server"
wait "$server" || true
exec sleep infinity
