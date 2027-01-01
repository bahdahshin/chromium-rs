// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `compose.mojom.ComposeStatus` from `components/compose/core/browser/compose_enums.mojom`.
//! No crate has the generated header, so the enum is ported from the `.mojom`
//! file. The values are those of the `.mojom` file.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeStatus {
    Ok = 0,
    ClientError = 1,
    Misconfiguration = 5,
    PermissionDenied = 6,
    ServerError = 7,
    InvalidRequest = 8,
    RequestThrottled = 9,
    RetryableError = 10,
    NonRetryableError = 11,
    UnsupportedLanguage = 12,
    Filtered = 13,
    Disabled = 14,
    Cancelled = 15,
    NoResponse = 16,
    Offline = 17,
    RequestTimeout = 18,
}
