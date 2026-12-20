FROM docker.io/library/rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819

# Refresh the snapshot and Chromium pin together.
RUN rm -f /etc/apt/sources.list.d/debian.sources \
 && printf '%s\n' \
   'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian/20261220T000000Z/ trixie main' \
   'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian-security/20261220T000000Z/ trixie-security main' \
   > /etc/apt/sources.list \
 && apt-get update \
 && apt-get install -y --no-install-recommends \
   chromium=156.0.8078.149-1~deb13u1 cmake curl fonts-liberation git musl-tools tzdata umoci unzip \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy rustfmt \
 && rustup target add x86_64-unknown-linux-musl \
 && ln -s /usr/local/cargo/bin/* /usr/local/bin/

RUN curl -fsSL https://github.com/denoland/deno/releases/download/v2.9.2/deno-x86_64-unknown-linux-gnu.zip -o /tmp/deno.zip \
 && echo '934d1bd5cb09eaed7f2e4a4fc58208d04a3c5c0fcde9f319d93d735265c67a4a  /tmp/deno.zip' | sha256sum -c - \
 && unzip /tmp/deno.zip -d /usr/local/bin \
 && rm /tmp/deno.zip

RUN curl -fsSL https://github.com/seuros/dictator/releases/download/dictator-v0.28.3/dictator-v0.28.3-x86_64-unknown-linux-gnu.tar.gz -o /tmp/dictator.tar.gz \
 && echo 'b7b76853d82328df08742995b1c4a1e9d47e553e3b53cbe5581952b42fdede59  /tmp/dictator.tar.gz' | sha256sum -c - \
 && tar -xzf /tmp/dictator.tar.gz -C /usr/local/bin dictator \
 && rm /tmp/dictator.tar.gz

ENV HOME=/tmp \
    CARGO_HOME=/tmp/cargo \
    CARGO_PROFILE_DEV_DEBUG=0 \
    DENO_DIR=/tmp/deno \
    BROWSER_EXECUTABLE=/usr/bin/chromium \
    CI=true
