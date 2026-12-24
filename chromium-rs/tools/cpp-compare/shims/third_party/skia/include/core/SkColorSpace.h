// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_SKCOLORSPACE_H_
#define CPP_COMPARE_SKCOLORSPACE_H_

#include "third_party/skia/include/core/SkRefCnt.h"

#define SK_API

struct skcms_Matrix3x3 {
  float vals[3][3];
};
struct skcms_TransferFunction {
  float g, a, b, c, d, e, f;
};
struct SkColorSpacePrimaries {
  float fRX, fRY, fGX, fGY, fBX, fBY, fWX, fWY;
};
class SkColorSpace;

namespace SkNamedPrimaries {
inline constexpr SkColorSpacePrimaries kRec709 = {};
inline constexpr SkColorSpacePrimaries kSMPTE_EG_432_1 = {};
}  // namespace SkNamedPrimaries

#endif  // CPP_COMPARE_SKCOLORSPACE_H_
