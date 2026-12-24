// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_SKHDRMETADATA_H_
#define CPP_COMPARE_SKHDRMETADATA_H_

#include <stdint.h>

#include "third_party/skia/include/core/SkColorSpace.h"
#include "third_party/skia/include/core/SkString.h"

namespace skhdr {
struct ContentLightLevelInformation {
  static ContentLightLevelInformation MakeUint16(uint16_t cll, uint16_t fall) {
    return {static_cast<float>(cll), static_cast<float>(fall)};
  }
  float fMaxCLL = 0;
  float fMaxFALL = 0;
  SkString toString() const { return {}; }
};
struct MasteringDisplayColorVolume {
  SkColorSpacePrimaries fDisplayPrimaries = {};
  float fMaximumDisplayMasteringLuminance = 0;
  float fMinimumDisplayMasteringLuminance = 0;
  SkString toString() const { return {}; }
};
struct AdaptiveGlobalToneMap {
  SkString toString() const { return {}; }
};
class Metadata;
}  // namespace skhdr

#endif  // CPP_COMPARE_SKHDRMETADATA_H_
