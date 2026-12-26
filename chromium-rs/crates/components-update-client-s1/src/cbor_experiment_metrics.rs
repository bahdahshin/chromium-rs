// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cbor/experiment_metrics.h`, the `cbor::internal`
//! namespace.

/// `cbor::internal::ShouldRecordMetrics`: metrics are recorded when the
/// experiment flag is not set.
pub const fn should_record_metrics(use_rust: Option<bool>) -> bool {
    use_rust.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_only_without_flag() {
        assert!(should_record_metrics(None));
        assert!(!should_record_metrics(Some(true)));
        assert!(!should_record_metrics(Some(false)));
    }
}
