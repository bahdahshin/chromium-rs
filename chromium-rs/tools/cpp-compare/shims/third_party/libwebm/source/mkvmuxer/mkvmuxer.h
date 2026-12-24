// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_MKVMUXER_H_
#define CPP_COMPARE_MKVMUXER_H_

namespace mkvmuxer {
struct Colour {
  enum Range {
    kUnspecifiedCr = 0,
    kBroadcastRange = 1,
    kFullRange = 2,
    kMcTcDefined = 3,
  };
};
}  // namespace mkvmuxer

#endif  // CPP_COMPARE_MKVMUXER_H_
