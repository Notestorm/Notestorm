#!/usr/bin/env bash
# Counts lines of code in each part of the core-language test, leaving out
# blank lines and comment-only lines. "Glue" is code that only exists to
# connect a core to Tauri.
#
#   tools/count-lines.sh
#
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
cd "$(dirname "$0")/.."

# Count non-blank lines that are not just a comment (// , //!, ///, /* */, *).
count() {
  cat "$@" | grep -v -E '^\s*$' | grep -v -E '^\s*(//|/\*|\*)' | wc -l | tr -d ' '
}

# Rust test code lives in `mod tests`/tests/ folders, Zig tests in `test "..."` blocks.
# For the core counts we strip Zig test blocks so both sides count only real code.
zig_without_tests() {
  awk '/^test "/{skip=1} skip&&/^}/{skip=0; next} !skip' "$@"
}

printf "%-48s %6s\n" "Part" "Lines"
printf "%-48s %6s\n" "Rust core (core-rust/src)" "$(count core-rust/src/*.rs)"
printf "%-48s %6s\n" "Zig core (core-zig/src, no tests, no C API)" \
  "$(zig_without_tests core-zig/src/links.zig core-zig/src/search.zig core-zig/src/storm.zig core-zig/src/storage.zig core-zig/src/root.zig | grep -v -E '^\s*$' | grep -v -E '^\s*//' | wc -l | tr -d ' ')"
echo
echo "Glue between Tauri and the core:"
printf "%-48s %6s\n" "  Rust core: none (Tauri calls it directly)" "0"
zc=$(count core-zig/src/c_api.zig)
zh=$(count core-zig/include/notestorm_core.h)
zr=$(count core-zig-rs/src/lib.rs)
zb=$(count core-zig-rs/build.rs)
printf "%-48s %6s\n" "  Zig core: C exports (c_api.zig)" "$zc"
printf "%-48s %6s\n" "  Zig core: C header (notestorm_core.h)" "$zh"
printf "%-48s %6s\n" "  Zig core: Rust bindings + safe wrapper (lib.rs)" "$zr"
printf "%-48s %6s\n" "  Zig core: Rust build script (build.rs)" "$zb"
printf "%-48s %6s\n" "  Zig core: total glue" "$((zc + zh + zr + zb))"
echo
printf "%-48s %6s\n" "Shared Tauri commands (app/src-tauri/src/lib.rs)" "$(count app/src-tauri/src/lib.rs)"
printf "%-48s %6s\n" "Shared web UI (app/src)" "$(count app/src/*.ts app/src/*.svelte)"
