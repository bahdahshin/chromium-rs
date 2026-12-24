// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_SKSTRING_H_
#define CPP_COMPARE_SKSTRING_H_

#include <string>

class SkString {
 public:
  const char* c_str() const { return value_.c_str(); }

 private:
  std::string value_;
};

#endif  // CPP_COMPARE_SKSTRING_H_
