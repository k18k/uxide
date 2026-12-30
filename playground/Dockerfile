# The playground with everything it needs to compile apps. From the folder of the
# repository:
#
#     docker build -f playground/Dockerfile -t uxide-playground .
FROM rust:1-slim

# `kill`, to stop a compiler that does not end, and `curl` for the editor.
RUN apt-get update && apt-get install -y --no-install-recommends procps curl ca-certificates && apt-get clean
RUN rustup target add wasm32-unknown-unknown && rustup component add rust-analyzer rust-src rustfmt

COPY . /uxide
WORKDIR /uxide
RUN cargo install --path crates/uxide-cli --locked --root /usr/local \
    && cargo install --path playground --locked --root /usr/local \
    && cargo clean

# Whoever writes code here gets a user with nothing of its own.
RUN useradd --create-home player && mkdir /data && chown -R player /data "$CARGO_HOME"
USER player
ENV PLAYGROUND_DIR=/data HOST=0.0.0.0 PORT=8080 UXIDE=/usr/local/bin/uxide
# Compiles Uxide and downloads the editor now and not at the first start, and
# proves that it works. `--build-arg RUST_ANALYZER=` leaves rust-analyzer out of
# that, for a small server that builds the image itself and runs without it.
ARG RUST_ANALYZER
RUN uxide-playground check

EXPOSE 8080
CMD ["uxide-playground"]
