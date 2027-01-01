#!/usr/bin/env bash
# Record vectors from real PHP (the oracle) for the Rust tests.
#
#   scripts/record.sh TARGET
#
# Each target runs oracle/recorders/<target>.php in the oracle image
# (php:8.4.27-cli-bookworm) and writes its JSON under the crate's
# tests/data/. The recorders load symfony/monolog-bundle and its
# dependencies from a Composer install of oracle/composer.json, made in
# upstream/oracle-vendor/ with the composer:2 image on first use.
#
# Targets: configuration, services, extension, run_time, bridge
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
[[ -d upstream ]] || { echo "Fetch upstream first (scripts/fetch-upstream.sh)" >&2; exit 1; }

docker=${DOCKER:-docker}
data=crates/monolog-bundle/tests/data

install() {
    local dir=upstream/oracle-vendor
    [[ -f $dir/vendor/autoload.php ]] && return 0
    mkdir -p "$dir"
    cp oracle/composer.json "$dir/composer.json"
    local ca=()
    [[ -f ${CA_BUNDLE:-} ]] && ca=(-v "$CA_BUNDLE:/ca.crt:ro" -e SSL_CERT_FILE=/ca.crt -e COMPOSER_CAFILE=/ca.crt)
    $docker run --rm -v "$root/$dir:/app" "${ca[@]}" -e HTTPS_PROXY -e https_proxy \
        -w /app composer:2 install --no-interaction --no-dev --ignore-platform-reqs >&2
}

oracle() { # recorder
    $docker run --rm -v "$root:/work:ro" -v "$root/upstream/oracle-vendor:/oracle:ro" \
        -w /work php:8.4.27-cli-bookworm php -d display_errors=stderr "$@"
}

record() { # target output
    local tmp
    tmp=$(mktemp)
    oracle "oracle/recorders/$1.php" > "$tmp"
    mkdir -p "$data"
    mv "$tmp" "$data/$2"
    echo "wrote $data/$2" >&2
}

target=${1:?usage: scripts/record.sh TARGET}
install
case "$target" in
    configuration) record configuration configuration.json ;;
    services) record services services.json ;;
    extension) record extension extension.json ;;
    run_time) record run_time run_time.json ;;
    bridge) record bridge bridge.json ;;
    *) echo "unknown target: $target" >&2; exit 2 ;;
esac
