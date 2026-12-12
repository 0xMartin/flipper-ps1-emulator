FROM rust:1.95-bookworm
RUN apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libsdl2-dev cmake && \
    apt-get clean
