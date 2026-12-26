// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Checks for Google email addresses. Ports `remoting/base/is_google_email.{h,cc}`.

/// The default email domain for Googlers.
const GOOGLER_EMAIL_DOMAIN: &str = "@google.com";

/// Returns true if `email_address` ends with `@google.com`, ignoring ASCII case.
pub fn is_google_email(email_address: &str) -> bool {
    match email_address.len().checked_sub(GOOGLER_EMAIL_DOMAIN.len()) {
        Some(start) => email_address
            .get(start..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(GOOGLER_EMAIL_DOMAIN)),
        None => false,
    }
}
