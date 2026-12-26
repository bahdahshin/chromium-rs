// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_requests/payments_request_constants.h`.

use chromium_base::time::TimeDelta;

/// The client-side timeout allowed for a card upload, create, or update request.
pub const UPLOAD_CARD_REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_millis(6500);
