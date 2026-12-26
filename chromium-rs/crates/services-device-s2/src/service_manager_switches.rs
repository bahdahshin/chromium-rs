// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/service_manager/switches.h` and `switches.cc`.

/// `service_manager::switches::kEnableTracing`.
pub const ENABLE_TRACING: &str = "enable-service-manager-tracing";

/// `service_manager::switches::kServiceRequestAttachmentName`. Declared in
/// this header and defined in
/// `services/service_manager/public/cpp/service_executable/switches.cc`; see
/// [`crate::service_executable_switches`].
pub const SERVICE_REQUEST_ATTACHMENT_NAME: &str = "service-request-attachment-name";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(ENABLE_TRACING, "enable-service-manager-tracing");
        assert_eq!(
            SERVICE_REQUEST_ATTACHMENT_NAME,
            "service-request-attachment-name"
        );
    }
}
