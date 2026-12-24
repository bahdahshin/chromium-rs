// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_GTEST_PROD_H_
#define CPP_COMPARE_GTEST_PROD_H_

#define FRIEND_TEST(suite, name) friend class suite##_##name##_Test

#endif  // CPP_COMPARE_GTEST_PROD_H_
