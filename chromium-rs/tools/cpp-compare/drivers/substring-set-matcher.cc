// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <set>

#include "base/substring_set_matcher/substring_set_matcher.h"
#include "driver.h"

void Run(In& in, Out& out) {
  std::vector<base::MatcherStringPattern> patterns;
  size_t count = in.U8();
  for (size_t i = 0; i < count; ++i) {
    std::string text = in.Text();
    patterns.emplace_back(text, in.U32());
  }
  base::SubstringSetMatcher matcher;
  bool built = matcher.Build(patterns);
  out.F("built", built);
  if (!built) {
    return;
  }
  out.F("empty", matcher.IsEmpty());
  while (!in.empty()) {
    std::string text = in.Text();
    std::set<base::MatcherStringPattern::ID> matches;
    out.F("match", matcher.Match(text, &matches));
    out.F("ids", matches);
    out.F("any", matcher.AnyMatch(text));
  }
}
