// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_target_type.h`.

/// Used to distinguish web developer and enterprise entities so that enterprise
/// reports are not sent to web developer endpoints and web developer reports
/// are not sent to enterprise endpoints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReportingTargetType {
    /// `kDeveloper`, the default.
    #[default]
    Developer,
    /// `kEnterprise`.
    Enterprise,
}
