FROM rust:1.100-bookworm
RUN rustup component add clippy rustfmt && \
    apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libsdl2-dev cmake && \
    apt-get clean && \
    rm -rf /var/lib/apt/lists/*
