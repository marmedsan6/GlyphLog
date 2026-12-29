# syntax=docker/dockerfile:1
FROM rust:1.99-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock build.rs ./
COPY migrations/ migrations/
COPY src/ src/
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    cargo build --release --locked --bin glyphlog-api-rust \
    && cp target/release/glyphlog-api-rust /glyphlog-api-rust

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -o 100 -g 101 /app/uploads
WORKDIR /app
COPY --from=build /glyphlog-api-rust /usr/local/bin/
# Mismo UID/GID que FastAPI para reutilizar las subidas durante el rollback.
USER 100:101
ENV GLYPHLOG_RUST_BIND=0.0.0.0:8000
EXPOSE 8000
HEALTHCHECK --interval=5s --timeout=3s --start-period=5s --retries=5 \
    CMD ["glyphlog-api-rust", "--healthcheck"]
CMD ["glyphlog-api-rust"]
