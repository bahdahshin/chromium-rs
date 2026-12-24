// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "net/http/http_chunked_decoder.h"

void Run(In& in, Out& out) {
  net::HttpChunkedDecoder decoder =
      net::HttpChunkedDecoder::CreateForTesting(/*use_rust=*/false);
  while (!in.empty()) {
    std::vector<uint8_t> piece = in.Block();
    int size = decoder.FilterBuf(piece);
    out.F("ok", size >= 0);
    if (size < 0) {
      out.F("error", size);
      return;
    }
    out.Hex("data", piece.data(), size);
    out.F("eof", decoder.reached_eof());
    out.F("after", decoder.bytes_after_eof());
  }
}
