FROM rust:1.99.1-bookworm

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

RUN rustup target add wasm32-unknown-unknown \
    && rustup component add clippy rustfmt

# Los binarios publicados evitan recompilar el empaquetador y sus dependencias.
# La versión de wasm-bindgen debe coincidir con la del crate en Cargo.lock.
RUN curl -fsSL https://github.com/trunk-rs/trunk/releases/download/v0.21.14/trunk-x86_64-unknown-linux-musl.tar.gz \
        | tar -xz -C /usr/local/bin trunk \
    && mkdir -p /tmp/bindgen /tmp/binaryen \
    && curl -fsSL https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.114/wasm-bindgen-0.2.114-x86_64-unknown-linux-musl.tar.gz \
        | tar -xz --strip-components=1 -C /tmp/bindgen \
    && install /tmp/bindgen/wasm-bindgen /usr/local/bin/ \
    && curl -fsSL https://github.com/WebAssembly/binaryen/releases/download/version_123/binaryen-version_123-x86_64-linux.tar.gz \
        | tar -xz --strip-components=1 -C /tmp/binaryen \
    && install /tmp/binaryen/bin/wasm-opt /usr/local/bin/ \
    && cp -a /tmp/binaryen/lib/. /usr/local/lib/ \
    && ldconfig \
    && trunk --version && wasm-bindgen --version && wasm-opt --version \
    && rm -r /tmp/bindgen /tmp/binaryen

ENV CARGO_TARGET_DIR=/target
WORKDIR /app
