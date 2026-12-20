#!/bin/sh
set -eu

bin=$1
root=$2
headers=$(readelf --program-headers --wide "$bin")
if printf '%s\n' "$headers" | grep -qw INTERP; then
    printf '%s\n' "Cannot package a dynamically linked binary in scratch: $bin" >&2
    exit 1
fi
"$bin" --help >/dev/null
install -Dm755 "$bin" "$root/usr/local/bin/quest-log"
install -Dm644 /etc/ssl/certs/ca-certificates.crt "$root/etc/ssl/certs/ca-certificates.crt"
install -Dm644 /usr/share/zoneinfo/Europe/Berlin "$root/usr/share/zoneinfo/Europe/Berlin"
mkdir -m 0755 "$root/data"
