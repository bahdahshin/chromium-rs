// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/error_util.h` and `.cc`.

use crate::error_types::{CryptohomeErrorTypes, ErrorWrapper};

/// `cryptohome::HasError`. True if the code is not `CRYPTOHOME_ERROR_NOT_SET`.
pub fn has_error<P: CryptohomeErrorTypes>(error: &ErrorWrapper<P>) -> bool {
    error.code() != P::error_not_set()
}

/// `cryptohome::ErrorMatches`. True if the legacy code of `value` is `error_code`.
pub fn error_matches<P: CryptohomeErrorTypes>(
    value: &ErrorWrapper<P>,
    error_code: P::Code,
) -> bool {
    value.code() == error_code
}
