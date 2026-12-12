# Multi-stage minimal headless Sculta HTTP microservice (FROM scratch, non-root UID 65534)
# Pinned to the workspace MSRV (rust-version = "1.82" in Cargo.toml) for reproducible builds.
FROM rust:1.82-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY grammar ./grammar
# No `-C target-feature=+crt-static`: musl targets already link statically by
# default, and forcing it breaks proc-macro crates (serde_derive) on musl.
RUN RUSTFLAGS="--remap-path-prefix=/root=/home" \
    cargo build --locked --profile static-release -p sculta-server -p sculta-cli

FROM scratch
COPY --from=builder /src/target/static-release/sculta-server /sculta-server
COPY --from=builder /src/target/static-release/sculta /sculta
# Binds all interfaces (required for container networking). Set SCULTA_AUTH_TOKEN to
# require `Authorization: Bearer <token>` on every endpoint except /health; without it
# the server logs a startup warning and serves unauthenticated.
ENV SCULTA_BIND=0.0.0.0:8080
EXPOSE 8080
USER 65534:65534
ENTRYPOINT ["/sculta-server"]