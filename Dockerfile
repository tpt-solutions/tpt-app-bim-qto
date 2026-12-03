# SPDX-License-Identifier: MIT OR Apache-2.0
# tpt-app-bim-qto-server image. Stateless, non-root (todo.md Phase 1, spec §12).
# Build:  docker build -t tpt-app-bim-qto-server .
# Run:    docker run --rm -p 8080:8080 -e TPT_BIND_ADDR=0.0.0.0:8080 tpt-app-bim-qto-server

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p tpt-app-bim-qto-server \
 && cp target/release/tpt-app-bim-qto-server /tmp/server

# Distroless base: no shell, no package manager, runs as the nonroot user (uid 65532).
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /tmp/server /usr/local/bin/tpt-app-bim-qto-server
ENV TPT_BIND_ADDR=0.0.0.0:8080 \
    TPT_SHUTDOWN_GRACE_SECS=25
EXPOSE 8080
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/tpt-app-bim-qto-server"]
