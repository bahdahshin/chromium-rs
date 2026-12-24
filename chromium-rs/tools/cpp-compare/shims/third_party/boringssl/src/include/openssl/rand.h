// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Stand-in for a header that is not in the Chromium repository. It declares
// only what the compared sources need in order to compile.

#ifndef CPP_COMPARE_RAND_H_
#define CPP_COMPARE_RAND_H_

#include <stddef.h>
#include <stdint.h>

extern "C" {
int RAND_bytes(uint8_t* buf, size_t len);
int RAND_get_system_entropy_for_custom_prng(uint8_t* buf, size_t len);
}

#endif  // CPP_COMPARE_RAND_H_
