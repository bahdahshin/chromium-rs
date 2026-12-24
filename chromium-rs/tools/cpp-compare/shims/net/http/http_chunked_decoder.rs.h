// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that the build generates from Chromium's own Rust
// version of this decoder. The comparison only calls the C++ version.

#ifndef CPP_COMPARE_HTTP_CHUNKED_DECODER_RS_H_
#define CPP_COMPARE_HTTP_CHUNKED_DECODER_RS_H_

#include <memory>

#include "base/containers/span.h"

namespace rust {
template <typename T>
using Box = std::unique_ptr<T>;
template <typename T>
using Slice = base::span<T>;
}  // namespace rust

namespace net::ffi {
struct HttpChunkedDecoder {
  bool reached_eof() const { __builtin_trap(); }
  int bytes_after_eof() const { __builtin_trap(); }
  int filter_buf(base::span<uint8_t>) { __builtin_trap(); }
};
inline std::unique_ptr<HttpChunkedDecoder> new_http_chunked_decoder() {
  __builtin_trap();
}
}  // namespace net::ffi

#endif  // CPP_COMPARE_HTTP_CHUNKED_DECODER_RS_H_
