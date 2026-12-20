FROM docker.io/library/rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS builder

RUN apt-get update && apt-get install -y --no-install-recommends musl-tools tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add x86_64-unknown-linux-musl

WORKDIR /app
COPY Cargo.toml Cargo.lock build.rs ./
COPY .cargo ./.cargo
COPY src ./src
COPY x ./x
COPY migrations ./migrations
COPY static ./static
COPY .ci/image-rootfs.sh ./.ci/
RUN cargo x build --release --triple x86_64-unknown-linux-musl \
 && sh .ci/image-rootfs.sh target/x86_64-unknown-linux-musl/release/quest-log /rootfs

FROM scratch
COPY --from=builder /rootfs/ /
ENV PORT=3000 \
    QUEST_LOG_BIND_ADDR=0.0.0.0 \
    QUEST_LOG_DATA_DIR=/data \
    TZ=Europe/Berlin
EXPOSE 3000/tcp
ENTRYPOINT ["/usr/local/bin/quest-log"]
LABEL org.opencontainers.image.source=https://github.com/bugabinga/quest-log \
      org.opencontainers.image.licenses=MIT
