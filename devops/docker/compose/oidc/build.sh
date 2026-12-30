#!/usr/bin/env bash
# Build only committed Atlas inputs. Use the same Dockerfiles as the release images.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
revision=$(git rev-parse --short=8 HEAD)
stage=$(mktemp -d)
trap 'rm -f "$stage/Dockerfile"; rmdir "$stage"' EXIT
# The normal server uses public WebPKI roots. Add native roots for this
# test image so SSL_CERT_FILE can point to the throwaway Keycloak CA.
sed 's/cargo build --release/cargo build --features reqwest\/rustls-tls-native-roots --release/' \
  devops/docker/images/trogon-atlas-server/Dockerfile >"$stage/Dockerfile"
grep -q 'reqwest/rustls-tls-native-roots' "$stage/Dockerfile"
git archive --add-file="$stage/Dockerfile" HEAD rsworkspace proto |
  docker build -t "atlas-oidc-server:$revision-ca" -
git archive HEAD rsworkspace proto tsworkspace devops/docker/images |
  docker build -t "atlas-oidc-studio:$revision" -f devops/docker/images/trogon-atlas-studio/Dockerfile -
