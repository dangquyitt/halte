#!/bin/sh
set -eu

repo="dangquyitt/halte"
install_dir="${HALTE_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
    echo "halte install: $*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || fail "$1 is required"
}

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os/$arch" in
        Darwin/arm64) echo aarch64-apple-darwin ;;
        Linux/x86_64 | Linux/amd64) echo x86_64-unknown-linux-gnu ;;
        Linux/aarch64 | Linux/arm64) echo aarch64-unknown-linux-gnu ;;
        *) fail "no prebuilt binary for $os $arch, build from source with cargo install" ;;
    esac
}

latest_tag() {
    url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")
    tag=${url##*/}
    case "$tag" in
        v*) echo "$tag" ;;
        *) fail "could not find the latest release" ;;
    esac
}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

need curl
need tar
target=$(detect_target)
tag="${HALTE_VERSION:-$(latest_tag)}"
case "$tag" in v*) ;; *) tag="v$tag" ;; esac
archive="halte-$tag-$target.tar.gz"
base="https://github.com/$repo/releases/download/$tag"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

echo "Downloading Halte $tag for $target"
curl -fsSL -o "$work/$archive" "$base/$archive" || fail "could not download $base/$archive"
curl -fsSL -o "$work/checksums.txt" "$base/checksums.txt" || fail "could not download checksums"

expected=$(awk -v name="$archive" '$2 == name { print $1 }' "$work/checksums.txt")
[ -n "$expected" ] || fail "no checksum for $archive"
[ "$(sha256 "$work/$archive")" = "$expected" ] || fail "checksum mismatch for $archive"

tar -xzf "$work/$archive" -C "$work" halte
mkdir -p "$install_dir"
mv "$work/halte" "$install_dir/halte.new"
chmod 755 "$install_dir/halte.new"
mv "$install_dir/halte.new" "$install_dir/halte"

echo "Installed $("$install_dir/halte" --version) to $install_dir/halte"
case ":$PATH:" in
    *":$install_dir:"*) ;;
    *) echo "Add $install_dir to PATH, then run halte setup" ;;
esac
