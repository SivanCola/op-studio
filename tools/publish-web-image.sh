#!/usr/bin/env bash
# Join the per-platform web images, already pushed by digest, under one tag.
#
# Usage: publish-web-image.sh IMAGE TAG AMD64_DIGEST ARM64_DIGEST
#        publish-web-image.sh --self-test
#
# Prints `digest=<index digest>` for GITHUB_OUTPUT once the published tag is
# confirmed to serve every platform.

set -euo pipefail

publish() {
    [[ $# -eq 4 ]] || {
        printf 'usage: %s IMAGE TAG AMD64_DIGEST ARM64_DIGEST\n' "$0" >&2
        return 2
    }
    local image=$1 tag=$2 digest arch manifest
    shift 2
    for digest in "$@"; do
        [[ $digest =~ ^sha256:[0-9a-f]{64}$ ]] || {
            printf 'error: a platform image is missing its digest: %q\n' "$digest" >&2
            return 1
        }
    done
    docker buildx imagetools create --tag "$tag" "$image@$1" "$image@$2" >&2 || return 1
    manifest=$(docker buildx imagetools inspect "$tag" --format '{{json .Manifest}}') || return 1
    for arch in amd64 arm64; do
        jq -e --arg arch "$arch" \
            'any(.manifests[]?; .platform.os == "linux" and .platform.architecture == $arch)' \
            <<< "$manifest" >/dev/null || {
            printf 'error: %s has no linux/%s image\n' "$tag" "$arch" >&2
            return 1
        }
    done
    jq -er '"digest=" + .digest' <<< "$manifest"
}

self_test() {
    local amd arm index platforms='"amd64","arm64"' output
    amd=sha256:$(printf 'a%.0s' {1..64})
    arm=sha256:$(printf 'b%.0s' {1..64})
    index=sha256:$(printf 'c%.0s' {1..64})
    docker() {
        [[ $3 == inspect ]] || return 0
        jq -cn --arg digest "$index" "{digest: \$digest, manifests:
            [$platforms | {platform: {os: \"linux\", architecture: .}}]}"
    }
    output=$(publish example/web example/web:v1 "$amd" "$arm")
    [[ $output == "digest=$index" ]] || {
        printf 'self-test: unexpected output: %s\n' "$output" >&2
        return 1
    }
    if publish example/web example/web:v1 "$amd" '' 2>/dev/null; then
        printf 'self-test: a missing platform digest was accepted\n' >&2
        return 1
    fi
    platforms='"amd64"'
    if publish example/web example/web:v1 "$amd" "$arm" 2>/dev/null; then
        printf 'self-test: a tag without linux/arm64 was accepted\n' >&2
        return 1
    fi
    printf 'publish-web-image.sh: self-test passed.\n'
}

if [[ ${1-} == --self-test ]]; then
    self_test
else
    publish "$@"
fi
