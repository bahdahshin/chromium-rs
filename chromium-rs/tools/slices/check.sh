#!/bin/bash
# Copyright 2026 The Chromium Authors
# Use of this source code is governed by a BSD-style license that can be
# found in the LICENSE file.
#
# Checks one ported crate: formatting, Clippy, tests, no unsafe code, no
# ignored tests, no unfinished code, no outside dependencies, and that PORTED.tsv
# matches the code.
#
# Usage: check.sh CRATE

set -uo pipefail
cd "$(dirname "$0")/../../crates" || exit 2
crate=$1
# One build directory per crate, so that parallel runs do not wait for each other.
export CARGO_TARGET_DIR=$PWD/target/slices/$crate
# Without these the build directories fill the disk.
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
[[ -f $crate/Cargo.toml ]] || { echo "no such crate: $crate"; exit 2; }
failed=0
run() {
  local output
  if ! output=$("$@" 2>&1); then
    echo "FAILED: $*"
    echo "$output" | tail -n 60
    failed=1
  fi
}
forbid() {
  local found
  if found=$(grep -rnE --include='*.rs' "$2" "$crate"); then
    echo "FAILED: $1"
    echo "$found" | head -n 10
    failed=1
  fi
}
run cargo fmt -p "$crate" --check
run cargo clippy -q --offline -p "$crate" --all-targets -- -D warnings
run cargo test -q --offline -p "$crate"
forbid "unfinished code" '\b(todo|unimplemented)!|\bTODO\b|\bFIXME\b'
forbid "ignored or relaxed checks" '#\[ignore|allow\((unsafe|dead_code|unused|clippy::all|warnings)'
# A file that no `mod` names is not built, so nothing above has checked it.
built=$(cat "$CARGO_TARGET_DIR"/debug/deps/*.d 2>/dev/null | tr -s ' :' '\n' | grep '\.rs$' | sort -u)
while read -r file; do
  if ! grep -qxF -e "$file" -e "$PWD/$file" <<< "$built"; then
    echo "FAILED: not compiled, because no mod names it: $file"
    failed=1
  fi
done < <(find "$crate" -name '*.rs')
if sed -n '/^\[.*dependencies\]/,/^$/p' "$crate/Cargo.toml" | grep '=' | grep -v 'path = "\.\./'; then
  echo "FAILED: outside dependency"
  failed=1
fi
if [[ -f $crate/PORTED.tsv ]]; then
  PYTHONDONTWRITEBYTECODE=1 python3 ../tools/slices/functions.py check "$crate" || failed=1
fi
tests=$(grep -rhE --include='*.rs' '^\s*#\[test\]' "$crate" | wc -l)
echo "tests: $tests"
[[ $failed = 0 ]] && echo "OK"
exit $failed
