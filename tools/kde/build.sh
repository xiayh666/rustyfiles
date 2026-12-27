#!/usr/bin/env bash
# Build the Linux variant in a separate tree. Never replace the installed app.
set -euo pipefail
umask 077

usage() {
    cat <<'HELP'
Usage: tools/kde/build.sh [--offline] [--prepare-only]
  --offline       Use existing archives and the local Cargo registry only.
  --prepare-only  Check and apply the patches without invoking Cargo.

RF_ARCHIVE_DIR   Read the four pinned source archives from this directory.
                 If unset, cache them under XDG_CACHE_HOME/rustyfiles-kde.
CARGO_TARGET_DIR Reuse a Cargo target directory (optional).
CARGO_BUILD_JOBS Number of concurrent compile jobs (default 4).
HELP
}

prepare=false
offline=false
for option in "$@"; do
    case "$option" in
        --prepare-only) prepare=true ;;
        --offline) offline=true ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
done

here=$(cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(cd -- "$here/../.." && pwd -P)
if [[ $(git -C "$repo" rev-parse --show-toplevel) != "$repo" ]]; then
    echo "Run this script from a Git checkout of the kde-frosted branch." >&2
    exit 1
fi
cache="${XDG_CACHE_HOME:-$HOME/.cache}/rustyfiles-kde"
mkdir -p -- "$cache"
work=$(mktemp -d "$cache/build.XXXXXXXX")
printf 'Build tree: %s\n' "$work"
app="$work/fix/app"
gpui="$work/fix/gpui"
mkdir -p -- "$app"
# Copy tracked working files (including local edits) but never a target folder,
# an untracked settings file or the Git repository.
git -C "$repo" ls-files -z -- . ':!tools/kde' |
    tar -C "$repo" --null -T - -cf - |
    tar -C "$app" -xf -

unpack() {
    local name=$1 upstream=$2 revision=$3 expected=$4 dest=$5
    local source="${RF_ARCHIVE_DIR:-$cache/archives}/$name.tar.gz"
    if [[ ! -f $source ]]; then
        if "$offline" || [[ -n ${RF_ARCHIVE_DIR:-} ]]; then
            printf 'Missing archive: %s\n' "$source" >&2
            exit 1
        fi
        mkdir -p -- "$cache/archives"
        curl --fail --location --silent --show-error --retry 3 --proto '=https' \
            "https://codeload.github.com/$upstream/tar.gz/$revision" \
            --output "$work/$name.tar.gz"
        source="$work/$name.tar.gz"
    fi
    if [[ $(sha256sum < "$source" | cut -d' ' -f1) != "$expected" ]]; then
        printf 'SHA-256 mismatch for %s at %s\n' "$upstream" "$source" >&2
        exit 1
    fi
    mkdir -p -- "$dest"
    tar --no-same-owner --strip-components=1 -C "$dest" -xzf "$source"
    if [[ $source == "$work/$name.tar.gz" ]]; then
        mv -- "$source" "$cache/archives/"
    fi
}

unpack gpui gelenmedya/rf-gpui 53f1ec86814bedabd8a926401a0db8a3b95e85cd \
    e81e8a99d4c04e8df6876b76b7a2f6e9c0046da7e9d6d2e53dabaf93c23b462a "$gpui"
unpack filmcraft storytold/filmcraft c2f65871e998cca4700a74dbcf9348cab51fb06b \
    3d4281e35a6cb7e116bbd8b4134e6b62a26beea30f96f7314d90f837b43d29c4 "$work/filmcraft"
unpack fontkit zed-industries/font-kit 94b0f28166665e8fd2f53ff6d268a14955c82269 \
    902a9466b39fdcaa4a428b487474c4107028cbc92a8d2eee281193879f25f7a0 "$work/fontkit"
unpack xim zed-industries/xim-rs 16f35a2c881b815a2b6cdfd6687988e84f8447d8 \
    a1a2163b226b6103e1ac39932832439ae7003c1e7bd559ce63dc50b6d68610cc "$work/xim"

export GIT_CEILING_DIRECTORIES="$work/fix"
git -C "$gpui" apply --check "$here/gpui-linux.patch" "$here/gpui-pinned-paths.patch"
git -C "$app" apply --check "$here/app-pinned-paths.patch"
git -C "$gpui" apply "$here/gpui-linux.patch" "$here/gpui-pinned-paths.patch"
git -C "$app" apply "$here/app-pinned-paths.patch"
if "$prepare"; then
    printf 'Patched sources: %s\n' "$app"
    exit 0
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/out}"
if [[ $CARGO_TARGET_DIR != /* ]]; then
    export CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR"
fi
if "$offline"; then export CARGO_NET_OFFLINE=true; fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=debuginfo
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_INCREMENTAL=false
export CARGO_PROFILE_RELEASE_PANIC=unwind
export RUSTFLAGS="${RUSTFLAGS:--C link-arg=-fuse-ld=lld}"
cd "$app"
cargo build --locked --release -p rf-app --bin rustyfiles \
    --config 'profile.release.package.rf-app.opt-level=1' \
    --config 'profile.release.package.rf-app.codegen-units=64'
printf 'Built: %s/release/rustyfiles\n' "$CARGO_TARGET_DIR"
