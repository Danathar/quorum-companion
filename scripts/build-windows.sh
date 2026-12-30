#!/usr/bin/env bash
# Builds the Windows app: the Rust capture helper (capture/windows), smart-turn's ONNX Runtime
# and model (scripts/fetch-smart-turn.sh), the icons, then the Tauri bundle (.msi). Runs in Git
# Bash on a Windows runner. Unsigned: there is no code-signing certificate, so SmartScreen warns
# on first launch (see README).
set -euo pipefail

TARGET="${TARGET:-x86_64-pc-windows-msvc}"
case "$TARGET" in
  x86_64-pc-windows-msvc | aarch64-pc-windows-msvc) ;;
  *) echo "unsupported TARGET $TARGET" >&2; exit 2 ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
mkdir -p src-tauri/binaries
cargo build --locked --release --manifest-path capture/windows/Cargo.toml --target "$TARGET"
cp "capture/windows/target/$TARGET/release/quorum-capture.exe" \
  "src-tauri/binaries/quorum-capture-$TARGET.exe"
scripts/fetch-smart-turn.sh "$TARGET"
npx tauri icon app-icon.png --output src-tauri/icons

# `tauri build` downloads the WiX toolset the first time it bundles an .msi, and that download
# is the one step here that depends on a third-party host. A transient failure (a 5xx, a reset
# connection) used to turn the whole Windows job red, so retry the bundle: Tauri unpacks the
# toolset only after a download succeeds, so a retry starts clean. A real build error fails
# the same way each attempt and still fails the job.
attempts=3
for attempt in $(seq 1 "$attempts"); do
  if npx tauri build --target "$TARGET" --bundles msi; then
    exit 0
  fi
  if [ "$attempt" -lt "$attempts" ]; then
    echo "tauri build failed (attempt $attempt of $attempts); retrying in $((attempt * 20))s" >&2
    sleep $((attempt * 20))
  fi
done
echo "tauri build failed after $attempts attempts" >&2
exit 1
