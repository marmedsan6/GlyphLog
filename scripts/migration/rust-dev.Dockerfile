# Toolchain para compilar y verificar apps/api-rust sin instalar Rust en el host.
FROM rust:1.99-bookworm
RUN rustup component add clippy rustfmt
