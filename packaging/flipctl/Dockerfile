FROM debian:bookworm-slim
RUN apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        build-essential cmake ninja-build libsdl2-dev squashfs-tools desktop-file-utils file && \
    apt-get clean
