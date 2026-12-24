// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_ANNOTATIONS_H_
#define CPP_COMPARE_ANNOTATIONS_H_

#define CRUBIT_NEVER_BITWISE_RELOCATABLE
#define CRUBIT_UNSAFE_BITWISE_RELOCATABLE
#define CRUBIT_BITWISE_RELOCATABLE_STD_STRING_ONLY_ON_LIBCXX

#endif  // CPP_COMPARE_ANNOTATIONS_H_
