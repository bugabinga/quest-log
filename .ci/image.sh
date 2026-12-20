#!/bin/sh
set -eu

: "${CI_REV:?Expected Luci revision}"
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT

sh .ci/image-rootfs.sh "${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-musl/release/quest-log" "$d/root"
tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -C "$d/root" -cf "$d/layer.tar" data etc usr

image=$d/oci:quest-log
umoci init --layout "$d/oci"
umoci new --image "$image"
umoci raw add-layer --image "$image" --history.created 1970-01-01T00:00:00Z \
    --history.created_by "Pack Quest Log release binary" "$d/layer.tar"
umoci config --image "$image" --no-history --created 1970-01-01T00:00:00Z \
    --architecture amd64 --os linux \
    --config.entrypoint /usr/local/bin/quest-log --config.exposedports 3000/tcp \
    --config.env PORT=3000 --config.env QUEST_LOG_BIND_ADDR=0.0.0.0 \
    --config.env QUEST_LOG_DATA_DIR=/data --config.env TZ=Europe/Berlin \
    --config.label org.opencontainers.image.source=https://github.com/bugabinga/quest-log \
    --config.label org.opencontainers.image.licenses=MIT \
    --config.label "org.opencontainers.image.revision=$CI_REV"
umoci gc --layout "$d/oci"
tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -C "$d/oci" -cf image.tar .
