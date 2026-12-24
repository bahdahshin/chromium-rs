#!/bin/bash
# Copyright 2026 The Chromium Authors
# Use of this source code is governed by a BSD-style license that can be
# found in the LICENSE file.
#
# Builds the C++ side of the comparison from unmodified Chromium sources.
#
# Usage: build.sh CHROMIUM_SRC OUT_DIR [DRIVER...]
#
# CHROMIUM_SRC  Chromium checkout. Only the files in the repository are needed,
#               not the dependencies that gclient downloads.
# OUT_DIR       Receives one program per crate, in OUT_DIR/bin.
#
# CXX must be Clang 23 or newer with libc++ (default: clang++). Set ICU_DIR to
# the prefix of an ICU installation to build the query-parser driver.

set -euo pipefail

if [[ $# -lt 2 ]]; then
  sed -n '6,15s/^# \?//p' "$0" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
src=$(cd "$1" && pwd)
mkdir -p "$2/obj" "$2/bin"
out=$(cd "$2" && pwd)
shift 2
CXX=${CXX:-clang++}
ICU_DIR=${ICU_DIR:-}

# Sources each driver needs, relative to CHROMIUM_SRC.
declare -A sources=(
  [substring-set-matcher]="
    base/substring_set_matcher/matcher_string_pattern.cc
    base/substring_set_matcher/substring_set_matcher.cc"
  [vp8-parser]="
    media/parsers/ivf_parser.cc
    media/parsers/vp8_bool_decoder.cc
    media/parsers/vp8_parser.cc
    media/parsers/webp_parser.cc"
  [h264-parser]="
    media/parsers/h264_bit_reader.cc
    media/parsers/h264_level_limits.cc
    media/parsers/h264_parser.cc
    media/parsers/h264_poc.cc
    media/parsers/h26x_parser.cc"
  [vp9-parser]="
    media/base/decrypt_config.cc
    media/base/subsample_entry.cc
    media/base/encryption_pattern.cc
    ui/gfx/geometry/size.cc
    media/base/bit_reader.cc
    media/parsers/vp9_parser.cc
    media/parsers/vp9_raw_bits_reader.cc
    media/parsers/vp9_uncompressed_header_parser.cc"
  [webm-parser]="
    media/base/video_transformation.cc
    media/formats/webm/webm_colour_parser.cc
    media/formats/webm/webm_info_parser.cc
    media/formats/webm/webm_parser.cc
    media/formats/webm/webm_projection_parser.cc"
  [mp2t-parser]="
    base/functional/callback_internal.cc
    media/base/bit_reader.cc
    media/base/byte_queue.cc
    media/formats/mp2t/descriptors.cc
    media/formats/mp2t/timestamp_unroller.cc
    media/formats/mp2t/ts_packet.cc
    media/formats/mp2t/ts_section_cat.cc
    media/formats/mp2t/ts_section_pat.cc
    media/formats/mp2t/ts_section_pmt.cc
    media/formats/mp2t/ts_section_psi.cc"
  [websocket-frames]="
    net/http/http_util.cc
    net/websockets/websocket_deflate_parameters.cc
    net/websockets/websocket_errors.cc
    net/websockets/websocket_extension.cc
    net/websockets/websocket_extension_parser.cc
    net/websockets/websocket_frame.cc
    net/websockets/websocket_frame_parser.cc"
  [http-util]="
    net/http/http_byte_range.cc
    net/http/http_security_headers.cc
    net/http/http_util.cc"
  [parsed-cookie]="
    net/cookies/cookie_constants.cc
    net/cookies/cookie_inclusion_status.cc
    net/cookies/cookie_util.cc
    net/cookies/parsed_cookie.cc
    net/http/http_util.cc"
  [mp4-audio]="
    media/base/bit_reader.cc
    media/base/channel_layout.cc
    media/formats/mp4/aac.cc
    media/formats/mp4/ac3.cc
    media/formats/mp4/ac3_constants.cc
    media/formats/mp4/ac4.cc
    media/formats/mp4/dts.cc
    media/formats/mp4/dtsx.cc
    media/formats/mp4/eac3.cc"
  [http-chunked-decoder]="
    net/http/http_chunked_decoder.cc"
  [query-parser]="
    base/i18n/break_iterator.cc
    base/i18n/case_conversion.cc
    base/i18n/language_tag.cc
    components/query_parser/query_parser.cc
    components/query_parser/snippet.cc"
)

# Library code that several drivers use. The linker drops what is not needed.
common="
  base/strings/strcat.cc
  base/strings/string_number_conversions.cc
  base/strings/string_split.cc
  base/strings/string_util.cc
  base/strings/utf_string_conversion_utils.cc
  base/strings/utf_string_conversions.cc
  base/time/time.cc
  base/time/time_exploded_posix.cc
  base/time/time_now_posix.cc
  net/base/parse_number.cc
  third_party/abseil-cpp/absl/base/internal/raw_logging.cc
  third_party/abseil-cpp/absl/base/throw_delegate.cc
  third_party/abseil-cpp/absl/container/internal/hashtablez_sampler.cc
  third_party/abseil-cpp/absl/container/internal/raw_hash_set.cc
  third_party/abseil-cpp/absl/hash/internal/city.cc
  third_party/abseil-cpp/absl/hash/internal/hash.cc
  third_party/abseil-cpp/absl/numeric/int128.cc
  third_party/abseil-cpp/absl/strings/internal/utf8.cc
  third_party/abseil-cpp/absl/strings/numbers.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/arg.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/bind.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/extension.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/float_conversion.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/output.cc
  third_party/abseil-cpp/absl/strings/internal/str_format/parser.cc"

drivers=("$@")
if [[ ${#drivers[@]} -eq 0 ]]; then
  for name in "${!sources[@]}"; do
    if [[ $name == query-parser && -z $ICU_DIR ]]; then
      echo "ICU_DIR is not set, skipping query-parser" >&2
    else
      drivers+=("$name")
    fi
  done
fi

python3 "$here/make_buildflags.py" "$src" "$out/gen"

flags=(
  -std=c++23 -stdlib=libc++ -O1 -g1 -w
  # Release behavior: DCHECKs are off and a failed CHECK stops the program.
  -DNDEBUG -DOFFICIAL_BUILD
  # As in Chromium's own libc++ configuration.
  -D_LIBCPP_ABI_USE_WRAP_ITER_IN_STD_STRING_VIEW
  # Undefined behavior and bad memory accesses stop the program too.
  -fsanitize=address,undefined -fno-sanitize-recover=all
  # Makes use of uninitialized local variables visible and repeatable.
  -ftrivial-auto-var-init=pattern
  # Lets the linker drop unused functions, and with them most dependencies.
  -ffunction-sections -fdata-sections
  -I"$here/shims" -I"$out/gen" -I"$src"
  -I"$src/third_party/abseil-cpp"
  -I"$src/base/allocator/partition_allocator/src"
)
if [[ -n $ICU_DIR ]]; then
  # Chromium includes ICU headers by their path in third_party.
  for header in "$ICU_DIR"/include/unicode/*.h; do
    name=${header##*/}
    for part in common i18n; do
      wrapper="$out/icu/third_party/icu/source/$part/unicode/$name"
      if [[ ! -f $wrapper ]]; then
        mkdir -p "${wrapper%/*}"
        echo "#include <unicode/$name>" > "$wrapper"
      fi
    done
  done
  flags+=(-I"$out/icu" -isystem "$ICU_DIR/include")
fi

object() { echo "$out/obj/$(tr / _ <<<"${1#"$src/"}" | sed 's/^_//').o"; }

# Compiles each file that is newer than its object, four at a time.
files=("$here/drivers/main.cc" "$here/drivers/runtime.cc")
for name in "${drivers[@]}"; do
  files+=("$here/drivers/$name.cc")
  for file in ${sources[$name]} $common; do
    files+=("$src/$file")
  done
done
printf '%s\n' "${files[@]}" | sort -u | while read -r file; do
  object=$(object "$file")
  if [[ $file -nt $object || $here/drivers/driver.h -nt $object ]]; then
    # Drivers may read private members, to compare as much state as possible.
    extra=-fno-access-control
    [[ $file == "$here"/* ]] || extra=-w
    printf '%s\0%s\0%s\0' "$extra" "$file" "$object"
  fi
done | xargs -0 -r -n 3 -P 4 bash -c \
  'args=("$@"); n=${#args[@]}
   exec "${args[@]:0:n-2}" -c "${args[n-2]}" -o "${args[n-1]}"' _ \
  "$CXX" "${flags[@]}"

for name in "${drivers[@]}"; do
  objects=()
  for file in "$here/drivers/"{main,runtime,"$name"}.cc; do
    objects+=("$(object "$file")")
  done
  for file in ${sources[$name]} $common; do
    objects+=("$(object "$src/$file")")
  done
  libraries=()
  if [[ $name == query-parser ]]; then
    libraries=(-L"$ICU_DIR/lib" -Wl,-rpath,"$ICU_DIR/lib" -licuuc -licudata)
  fi
  "$CXX" -stdlib=libc++ -fuse-ld=lld -fsanitize=address,undefined \
    -Wl,--gc-sections -Wl,-rpath,"$(dirname "$("$CXX" -print-file-name=libc++.so)")" \
    "${objects[@]}" "${libraries[@]}" -o "$out/bin/$name"
  echo "built $out/bin/$name"
done
