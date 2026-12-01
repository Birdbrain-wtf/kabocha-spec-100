#!/usr/bin/env bash
# Put the runtime inside a clean polkadot-sdk checkout at the pinned commit (scripts/sdk-pin.sh),
# as a copy (not a symlink) so a container build can see it.
#   bash scripts/prepare-sdk.sh <sdk-dir>
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
source "$ROOT/scripts/sdk-pin.sh"
SDK=${1:?usage: prepare-sdk.sh <sdk-dir>}
if [ ! -e "$SDK/.git" ]; then
  git init -q "$SDK"
  git -C "$SDK" remote add origin https://github.com/paritytech/polkadot-sdk.git
  git -C "$SDK" fetch -q --depth 1 origin "$SDK_COMMIT"
  git -C "$SDK" checkout -q FETCH_HEAD
fi
[ "$(git -C "$SDK" rev-parse HEAD)" = "$SDK_COMMIT" ] || { echo "$SDK is not at $SDK_COMMIT"; exit 1; }
rm -rf "$SDK/templates/kabocha-runtime"
# RUNTIME_DIR=runtime-minimal for the reduced first upgrade (docs/minimal-upgrade.md).
cp -r "$ROOT/${RUNTIME_DIR:-runtime}" "$SDK/templates/kabocha-runtime"
grep -q '"templates/kabocha-runtime"' "$SDK/Cargo.toml" || \
  sed -i 's#^\t"templates/parachain/runtime",#\t"templates/parachain/runtime",\n\t"templates/kabocha-runtime",#' "$SDK/Cargo.toml"
grep -q '"templates/kabocha-runtime"' "$SDK/Cargo.toml"
# srtool builds with --locked, so record our crate in the SDK's lock file here. The guard
# fails the build if that changes anything except adding kabocha-runtime itself.
(cd "$SDK" && cargo metadata --format-version 1 >/dev/null)
ADDED=$(git -C "$SDK" diff -U0 Cargo.lock | grep '^+name = ' | sort -u)
REMOVED=$(git -C "$SDK" diff --numstat Cargo.lock | awk '{print $2}')
if [ "$ADDED" != '+name = "kabocha-runtime"' ] || [ "${REMOVED:-0}" != 0 ]; then
  echo "Cargo.lock changed beyond adding kabocha-runtime:"; git -C "$SDK" diff Cargo.lock; exit 1
fi
echo "sdk ready at $SDK ($SDK_COMMIT)"
