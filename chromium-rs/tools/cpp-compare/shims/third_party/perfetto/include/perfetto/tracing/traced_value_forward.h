// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_TRACED_VALUE_FORWARD_H_
#define CPP_COMPARE_TRACED_VALUE_FORWARD_H_

namespace perfetto {
class TracedArray;
class TracedDictionary;
class TracedValue;
template <typename MessageType>
class TracedProto;
template <typename T, class = void>
struct TraceFormatTraits;
// Has no `type`, so classes simply lose their tracing methods.
template <typename T, class Result = void>
struct check_traced_value_support {};
template <typename T>
void WriteIntoTracedValue(TracedValue&&, const T&);
}  // namespace perfetto

#endif  // CPP_COMPARE_TRACED_VALUE_FORWARD_H_
