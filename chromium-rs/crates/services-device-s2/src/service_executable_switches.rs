// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/service_manager/public/cpp/service_executable/switches.h`
//! and `switches.cc`.

/// `service_manager::switches::kServiceName`.
pub const SERVICE_NAME: &str = "service-name";

/// `service_manager::switches::kServiceRequestAttachmentName`. The same
/// value as in [`crate::service_manager_switches`].
pub const SERVICE_REQUEST_ATTACHMENT_NAME: &str = "service-request-attachment-name";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(SERVICE_NAME, "service-name");
        assert_eq!(
            SERVICE_REQUEST_ATTACHMENT_NAME,
            "service-request-attachment-name"
        );
    }
}
