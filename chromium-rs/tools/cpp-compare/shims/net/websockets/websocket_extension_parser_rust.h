// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_WEBSOCKET_EXTENSION_PARSER_RUST_H_
#define CPP_COMPARE_WEBSOCKET_EXTENSION_PARSER_RUST_H_

#include <string_view>

#include "net/websockets/websocket_extension_parser_ffi.h"

// The comparison only calls Chromium's C++ version of this parser. Chromium's
// own Rust version is not built.
namespace net::websocket_extension_parser_rust {
inline bool parse_websocket_extensions(std::string_view, Extensions) {
  __builtin_trap();
}
}  // namespace net::websocket_extension_parser_rust

#endif  // CPP_COMPARE_WEBSOCKET_EXTENSION_PARSER_RUST_H_
