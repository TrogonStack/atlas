FROM --platform=$BUILDPLATFORM bufbuild/buf:1.76.0@sha256:d81ef436d89faaffda2f5241ebccc9e4a5a9c3aed626a2dab1a54086b01487ed AS buf

FROM --platform=$BUILDPLATFORM node:26-alpine@sha256:6bd9ab43c0ec0190ca7b2d193906cb8b7edf6e7f4afa43ddeccd6452710bffb5 AS web-deps
COPY --from=buf /usr/local/bin/buf /usr/local/bin/buf
ARG BUILDARCH
ARG PNPM_VERSION=10.3.0
ARG PNPM_LINUXSTATIC_X64_SHA256=13319046c28ab9cf18838aea7a06afcba20156c90ee3f164b9e0d11360b0bbd9
ARG PNPM_LINUXSTATIC_ARM64_SHA256=faff1ae7eba0c51c8c05bb27565a897019c210331fcfb763d32db886ae004066
WORKDIR /src
RUN set -eu; \
    case "$BUILDARCH" in \
        amd64) pnpm_arch=x64; pnpm_sha256="$PNPM_LINUXSTATIC_X64_SHA256" ;; \
        arm64) pnpm_arch=arm64; pnpm_sha256="$PNPM_LINUXSTATIC_ARM64_SHA256" ;; \
        *) echo "unsupported BUILDARCH: $BUILDARCH" >&2; exit 1 ;; \
    esac; \
    wget -q -O /usr/local/bin/pnpm "https://github.com/pnpm/pnpm/releases/download/v${PNPM_VERSION}/pnpm-linuxstatic-${pnpm_arch}"; \
    echo "${pnpm_sha256}  /usr/local/bin/pnpm" > /tmp/pnpm.sha256; \
    sha256sum -c /tmp/pnpm.sha256; \
    rm -f /tmp/pnpm.sha256; \
    chmod +x /usr/local/bin/pnpm
RUN --mount=type=bind,source=tsworkspace,target=/mnt/tsworkspace \
    cp /mnt/tsworkspace/pnpm-workspace.yaml /mnt/tsworkspace/package.json /mnt/tsworkspace/pnpm-lock.yaml . \
 && mkdir -p webapps/studio \
 && cp /mnt/tsworkspace/webapps/studio/package.json webapps/studio/
RUN pnpm install --frozen-lockfile

FROM web-deps AS web
RUN --mount=type=bind,source=tsworkspace,target=/mnt/tsworkspace \
    cp -r /mnt/tsworkspace/. .

RUN --mount=type=bind,source=proto,target=/proto pnpm --filter trogon-atlas-studio run build

FROM --platform=$BUILDPLATFORM rust:1.100-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS builder
COPY --from=buf /usr/local/bin/buf /usr/local/bin/buf
ARG TARGETARCH
ARG BUILDARCH
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
# hadolint ignore=SC2086
RUN case "$TARGETARCH" in \
      amd64) triple=x86_64-unknown-linux-musl; gnu=x86_64-linux-gnu; pkg="gcc-x86-64-linux-gnu libc6-dev-amd64-cross" ;; \
      arm64) triple=aarch64-unknown-linux-musl; gnu=aarch64-linux-gnu; pkg="gcc-aarch64-linux-gnu libc6-dev-arm64-cross" ;; \
      *) echo "unsupported TARGETARCH=$TARGETARCH" >&2; exit 1 ;; \
    esac \
 && if [ "$TARGETARCH" = "$BUILDARCH" ]; then pkg=; fi \
 && apt-get update \
 && apt-get install -y --no-install-recommends pkg-config cmake $pkg \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add "$triple" \
 && echo "$triple" > /target.txt \
 && env_triple=$(echo "$triple" | tr 'a-z-' 'A-Z_') \
 && printf 'export CC_%s=%s-gcc\nexport CARGO_TARGET_%s_LINKER=%s-gcc\n' \
      "$(echo "$triple" | tr - _)" "$gnu" "$env_triple" "$gnu" > /cross.env

WORKDIR /src/rsworkspace
COPY --from=web /src/webapps/studio/dist /src/tsworkspace/webapps/studio/dist
COPY proto /src/proto
COPY rsworkspace .
RUN --mount=type=cache,target=/src/rsworkspace/target,id=trogon-atlas-studio-target-${TARGETARCH} \
    --mount=type=cache,target=/usr/local/cargo/registry,id=trogon-atlas-studio-cargo-registry-${TARGETARCH} \
    . /cross.env \
 && cargo build --release --locked -p trogon-atlas-studio --features embed --target "$(cat /target.txt)" \
 && cp "target/$(cat /target.txt)/release/trogon-atlas-studio" /usr/local/bin/trogon-atlas-studio

FROM web-deps AS dev
COPY --from=builder /usr/local/bin/trogon-atlas-studio /usr/local/bin/
WORKDIR /src/webapps/studio
CMD ["pnpm", "exec", "concurrently", "-k", "trogon-atlas-studio", "pnpm run dev:web --host 0.0.0.0 --port 80"]

FROM alpine:3.25@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e AS runtime
RUN apk upgrade --no-cache && apk add --no-cache ca-certificates
COPY --from=builder /usr/local/bin/trogon-atlas-studio /usr/local/bin/
USER 1000:1000
ENV HOST=0.0.0.0 PORT=80
EXPOSE 80
ENTRYPOINT ["/usr/local/bin/trogon-atlas-studio"]
