// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/embedder_isolation_info.{h,cc}`: how the embedder
//! isolates a site. The C++ keeps one `int64_t` for the unique instance id
//! and for the privileged feature id alike; so does this port.

/// `EmbedderIsolationInfo::Mode`. The order is the order of the C++ enum,
/// which is the order of the derived comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    None,
    Pdf,
    UniqueInstance,
    Privileged,
}

/// `EmbedderIsolationInfo`. The derived `PartialEq`, `Eq`, `PartialOrd` and
/// `Ord` compare the mode, then the id, as the defaulted C++ operators do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EmbedderIsolationInfo {
    mode: Mode,
    instance_id: i64,
}

impl EmbedderIsolationInfo {
    /// `CreateNone()`.
    pub fn create_none() -> Self {
        Self::from_parts(Mode::None, 0)
    }

    /// `CreateForPdf()`.
    pub fn create_for_pdf() -> Self {
        Self::from_parts(Mode::Pdf, 0)
    }

    /// `CreateForUniqueInstance(instance_id)`.
    ///
    /// # Panics
    ///
    /// Panics if `instance_id` is negative (`CHECK_GE`).
    pub fn create_for_unique_instance(instance_id: i64) -> Self {
        assert!(instance_id >= 0, "CHECK_GE(instance_id, 0)");
        Self::from_parts(Mode::UniqueInstance, instance_id)
    }

    /// `CreateForPrivileged(feature_id)`.
    ///
    /// # Panics
    ///
    /// Panics if `feature_id` is negative (`CHECK_GE`).
    pub fn create_for_privileged(feature_id: i64) -> Self {
        assert!(feature_id >= 0, "CHECK_GE(feature_id, 0)");
        Self::from_parts(Mode::Privileged, feature_id)
    }

    /// The private constructor `EmbedderIsolationInfo(Mode, int64_t)`.
    fn from_parts(mode: Mode, instance_id: i64) -> Self {
        Self { mode, instance_id }
    }

    /// `mode()`.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// `is_none()`.
    pub fn is_none(&self) -> bool {
        self.mode == Mode::None
    }

    /// `is_pdf()`.
    pub fn is_pdf(&self) -> bool {
        self.mode == Mode::Pdf
    }

    /// `is_unique_instance()`.
    pub fn is_unique_instance(&self) -> bool {
        self.mode == Mode::UniqueInstance
    }

    /// `is_privileged()`.
    pub fn is_privileged(&self) -> bool {
        self.mode == Mode::Privileged
    }

    /// `instance_id()`: the id for a unique instance, and nothing otherwise.
    pub fn instance_id(&self) -> Option<i64> {
        (self.mode == Mode::UniqueInstance).then_some(self.instance_id)
    }

    /// `privileged_feature_id()`: the id for a privileged embedder, and
    /// nothing otherwise.
    pub fn privileged_feature_id(&self) -> Option<i64> {
        (self.mode == Mode::Privileged).then_some(self.instance_id)
    }

    /// `ToDebugString()`.
    pub fn to_debug_string(&self) -> String {
        match self.mode {
            Mode::None => "none".to_string(),
            Mode::Pdf => "pdf".to_string(),
            Mode::UniqueInstance => format!("unique_instance(id={})", self.instance_id),
            Mode::Privileged => format!("privileged(feature_id={})", self.instance_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privileged() {
        let info = EmbedderIsolationInfo::create_for_privileged(7);
        assert_eq!(info.mode(), Mode::Privileged);
        assert!(info.is_privileged());
        assert!(!info.is_none());
        assert!(!info.is_pdf());
        assert!(!info.is_unique_instance());
        assert_eq!(info.privileged_feature_id(), Some(7));
        // The unique-instance accessor is empty for privileged infos.
        assert_eq!(info.instance_id(), None);
    }

    // Same feature id compares equal (so instances of one feature may share a
    // process); different feature ids do not (so distinct features never do).
    #[test]
    fn privileged_equality_groups_by_feature_id() {
        let a = EmbedderIsolationInfo::create_for_privileged(1);
        let b = EmbedderIsolationInfo::create_for_privileged(1);
        let c = EmbedderIsolationInfo::create_for_privileged(2);
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    // Privileged is distinct from every other mode, so privileged content never
    // shares a SiteInfo (hence a process) with ordinary or other embedder-
    // isolated content.
    #[test]
    fn privileged_distinct_from_other_modes() {
        let privileged = EmbedderIsolationInfo::create_for_privileged(0);
        assert_ne!(privileged, EmbedderIsolationInfo::create_none());
        assert_ne!(privileged, EmbedderIsolationInfo::create_for_pdf());
        assert_ne!(
            privileged,
            EmbedderIsolationInfo::create_for_unique_instance(0)
        );
    }

    #[test]
    fn privileged_debug_string() {
        assert_eq!(
            EmbedderIsolationInfo::create_for_privileged(3).to_debug_string(),
            "privileged(feature_id=3)"
        );
    }

    #[test]
    fn other_modes_and_debug_strings() {
        assert_eq!(
            EmbedderIsolationInfo::create_none().to_debug_string(),
            "none"
        );
        assert_eq!(
            EmbedderIsolationInfo::create_for_pdf().to_debug_string(),
            "pdf"
        );
        assert_eq!(
            EmbedderIsolationInfo::create_for_unique_instance(9).to_debug_string(),
            "unique_instance(id=9)"
        );
        assert_eq!(
            EmbedderIsolationInfo::create_for_unique_instance(9).instance_id(),
            Some(9)
        );
        assert_eq!(EmbedderIsolationInfo::create_none().instance_id(), None);
        assert!(EmbedderIsolationInfo::create_for_pdf().is_pdf());
        assert!(EmbedderIsolationInfo::create_none().is_none());
    }

    #[test]
    fn ordering_compares_mode_then_id() {
        let none = EmbedderIsolationInfo::create_none();
        let pdf = EmbedderIsolationInfo::create_for_pdf();
        let unique = EmbedderIsolationInfo::create_for_unique_instance(1);
        let privileged = EmbedderIsolationInfo::create_for_privileged(0);
        assert!(none < pdf);
        assert!(pdf < unique);
        assert!(unique < privileged);
        assert!(
            EmbedderIsolationInfo::create_for_unique_instance(1)
                < EmbedderIsolationInfo::create_for_unique_instance(2)
        );
    }

    #[test]
    #[should_panic]
    fn negative_unique_instance_id_is_refused() {
        let _ = EmbedderIsolationInfo::create_for_unique_instance(-1);
    }

    #[test]
    #[should_panic]
    fn negative_feature_id_is_refused() {
        let _ = EmbedderIsolationInfo::create_for_privileged(-1);
    }
}
