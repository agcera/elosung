# Build context: repository root (docker build -f backend/Dockerfile .)
# Compiles on the builder's own processor for the target one; emulating the compiler is many times slower.
FROM --platform=$BUILDPLATFORM rust:1-trixie@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2 AS build
ARG TARGETARCH
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
RUN case "$TARGETARCH" in \
      amd64) cpu=x86_64 ;; \
      arm64) cpu=aarch64 ;; \
      *) echo "unsupported architecture: $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && apt-get update \
 && apt-get install -y "gcc-$(echo "$cpu" | tr _ -)-linux-gnu" \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add "$cpu-unknown-linux-gnu" \
 && echo "$cpu-unknown-linux-gnu" > /target
WORKDIR /src
COPY backend/ .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,id=elosung-target-$TARGETARCH \
    cargo build --release --locked -p elosung-api --target "$(cat /target)" \
 && cp "target/$(cat /target)/release/elosung-api" /elosung-api

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 elosung
COPY --from=build /elosung-api /usr/local/bin/elosung-api
COPY backend/seeds/company.json /usr/local/share/elosung/company.json
ENV SEED_COMPANY_FILE=/usr/local/share/elosung/company.json
USER elosung
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD curl -fsS http://127.0.0.1:8080/api/v1/health || exit 1
ENTRYPOINT ["elosung-api"]
