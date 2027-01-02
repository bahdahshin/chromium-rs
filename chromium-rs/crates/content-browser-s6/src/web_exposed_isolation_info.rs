// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/web_exposed_isolation_info.h and
//! web_exposed_isolation_info.cc.

use std::cmp::Ordering;
use std::fmt;

use url_s3::origin::Origin;

/// Trace output of a `WebExposedIsolationInfo`, as the protobuf message
/// `perfetto::protos::pbzero::WebExposedIsolationInfo` in C++.
pub trait WebExposedIsolationInfoTraceProto {
    fn set_is_isolated(&mut self, is_isolated: bool);
    /// The origin in debug form, as bytes.
    fn set_origin(&mut self, origin: &[u8]);
    fn set_is_isolated_application(&mut self, is_isolated_application: bool);
}

/// Represents the isolation level of a page or group of pages. This is used
/// for process allocation and to selectively enable powerful features such
/// as `SharedArrayBuffer` and Direct Sockets.
///
/// Three levels of isolation are represented:
///
/// 1. Non-isolated contexts.
/// 2. Cross-origin isolation, as defined in the HTML specification. This is
///    computed purely by examining the `Cross-Origin-Opener-Policy` and
///    `Cross-Origin-Embedder-Policy` headers on a response.
/// 3. Isolated application contexts, which correspond to Isolated Contexts as
///    defined in the Isolated Web Apps specification. The embedder is
///    responsible for deciding whether a cross-origin isolated environment
///    can qualify for this level.
#[derive(Clone, Debug)]
pub struct WebExposedIsolationInfo {
    /// If `None`, the pages are not isolated and `crossOriginIsolated` is
    /// false. If it has a value, all these pages share the same top-level
    /// origin, which ensures they can be put in the same process.
    origin: Option<Origin>,
    /// True for applications that have opted into a context with additional
    /// isolation above and beyond what COOP/COEP provides.
    isolated_application: bool,
}

impl WebExposedIsolationInfo {
    fn new(origin: Option<Origin>, isolated_application: bool) -> Self {
        WebExposedIsolationInfo {
            origin,
            isolated_application,
        }
    }

    /// Creates a non-isolated context.
    pub fn create_non_isolated() -> Self {
        Self::new(None, false)
    }

    /// Creates a cross-origin isolated context for `origin`.
    pub fn create_isolated(origin: &Origin) -> Self {
        Self::new(Some(origin.clone()), false)
    }

    /// Creates an isolated application context for `origin`.
    pub fn create_isolated_application(origin: &Origin) -> Self {
        Self::new(Some(origin.clone()), true)
    }

    /// Returns true if `a` and `b` are compatible. Two valid values are
    /// compared with `==`.
    pub fn are_compatible(a: &Self, b: &Self) -> bool {
        a == b
    }

    /// Compares two optional values, as the `std::optional` overloads of
    /// `AreCompatible()` do. An empty value is compatible with any value.
    ///
    /// This is useful because a navigation may return an empty value to the
    /// process model, for example when the final network response is not yet
    /// known.
    pub fn are_compatible_optional(a: Option<&Self>, b: Option<&Self>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => Self::are_compatible(a, b),
            _ => true,
        }
    }

    /// Returns true for isolated contexts created with `create_isolated()` or
    /// `create_isolated_application()`, and false for contexts created with
    /// `create_non_isolated()`. This corresponds to cross-origin isolation.
    pub fn is_isolated(&self) -> bool {
        self.origin.is_some()
    }

    /// Returns true for contexts created with `create_isolated_application()`.
    pub fn is_isolated_application(&self) -> bool {
        self.origin.is_some() && self.isolated_application
    }

    /// Returns the top-level origin shared across pages with this
    /// cross-origin isolation status. Only valid if `is_isolated()` is true.
    ///
    /// # Panics
    ///
    /// Panics if `is_isolated()` is false.
    pub fn origin(&self) -> &Origin {
        debug_assert!(
            self.is_isolated(),
            "The origin() getter should only be used for WebExposedIsolationInfo's where is_isolated() is true."
        );
        match &self.origin {
            Some(origin) => origin,
            None => panic!("origin() called on a non-isolated WebExposedIsolationInfo"),
        }
    }

    /// Non-isolated < isolated < isolated application. All non-isolated
    /// contexts are equivalent. Origins order the isolated contexts.
    ///
    /// # Panics
    ///
    /// Panics if both values are isolated, or both are non-isolated, in a way
    /// that breaks the comparison rules of `operator<`. In practice, `self` and
    /// `b` must have matching isolation levels whenever the check below is
    /// reached.
    pub fn is_less_than(&self, b: &Self) -> bool {
        // Non-isolated < isolated < isolated application.
        if self.is_isolated_application() != b.is_isolated_application() {
            return !self.is_isolated_application();
        }
        if self.is_isolated() != b.is_isolated() {
            return !self.is_isolated();
        }
        // Within isolated and isolated application, compare the origins.
        if self.is_isolated() {
            assert!(
                b.is_isolated(),
                "comparison of an isolated and a non-isolated value"
            );
            return self.origin() < b.origin();
        }
        // Non-isolated == non-isolated.
        assert!(
            !self.is_isolated() && !b.is_isolated(),
            "comparison of non-isolated values"
        );
        false
    }

    /// Writes the values into a trace.
    pub fn write_into_trace(&self, proto: &mut impl WebExposedIsolationInfoTraceProto) {
        proto.set_is_isolated(self.is_isolated());
        if self.is_isolated() {
            // `origin_->GetDebugString()` in C++, with the default `include_nonce`.
            proto.set_origin(&self.origin().get_debug_string(true));
        }
        proto.set_is_isolated_application(self.is_isolated_application());
    }
}

impl PartialEq for WebExposedIsolationInfo {
    fn eq(&self, b: &Self) -> bool {
        if self.is_isolated_application() != b.is_isolated_application() {
            return false;
        }
        if self.is_isolated() != b.is_isolated() {
            return false;
        }
        // Isolated values are compared by same-origin, not by `==` of the
        // origins.
        if self.is_isolated() && !self.origin().is_same_origin_with(b.origin()) {
            return false;
        }
        true
    }
}

impl PartialOrd for WebExposedIsolationInfo {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        if self == b {
            Some(Ordering::Equal)
        } else if self.is_less_than(b) {
            Some(Ordering::Less)
        } else if b.is_less_than(self) {
            Some(Ordering::Greater)
        } else {
            None
        }
    }
}

impl fmt::Display for WebExposedIsolationInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{")?;
        if self.is_isolated() {
            write!(f, "{}", self.origin())?;
            if self.is_isolated_application() {
                write!(f, " (application)")?;
            }
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(host: &str) -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), host.as_bytes().to_vec(), 443)
    }

    #[test]
    #[should_panic]
    fn non_isolated_origin_panics() {
        let info = WebExposedIsolationInfo::create_non_isolated();
        assert!(!info.is_isolated());
        assert!(!info.is_isolated_application());
        let _ = info.origin();
    }

    #[test]
    fn isolated() {
        let o = origin("example.com");
        let info = WebExposedIsolationInfo::create_isolated(&o);
        assert!(info.is_isolated());
        assert!(!info.is_isolated_application());
        assert_eq!(*info.origin(), o);
    }

    #[test]
    fn isolated_application() {
        let o = origin("example.com");
        let info = WebExposedIsolationInfo::create_isolated_application(&o);
        assert!(info.is_isolated());
        assert!(info.is_isolated_application());
        assert_eq!(*info.origin(), o);
    }

    #[test]
    fn comparisons() {
        let non_a = WebExposedIsolationInfo::create_non_isolated();
        let non_b = WebExposedIsolationInfo::create_non_isolated();
        // All non-isolated values are equivalent.
        assert_eq!(non_a, non_a);
        assert_eq!(non_a, non_b);
        assert_eq!(non_b, non_a);
        assert!(!non_a.is_less_than(&non_b));
        assert!(!non_b.is_less_than(&non_a));

        let origin_a = origin("aaa.example");
        let origin_b = origin("bbb.example");
        let isolated_a = WebExposedIsolationInfo::create_isolated(&origin_a);
        let isolated_b = WebExposedIsolationInfo::create_isolated(&origin_b);
        assert_eq!(isolated_a, isolated_a);
        assert!(non_a < isolated_a);
        assert!(!isolated_a.is_less_than(&non_a));
        assert!(isolated_a < isolated_b);
        assert!(!isolated_b.is_less_than(&isolated_a));

        let app_a = WebExposedIsolationInfo::create_isolated_application(&origin_a);
        let app_b = WebExposedIsolationInfo::create_isolated_application(&origin_b);
        assert_eq!(app_a, app_a);
        assert!(non_a < app_a);
        assert!(!app_a.is_less_than(&non_a));
        assert!(isolated_a < app_a);
        assert!(!app_a.is_less_than(&isolated_a));
        assert!(app_a < app_b);
        assert!(!app_b.is_less_than(&app_a));
    }

    #[test]
    fn are_compatible_functions() {
        let origin_a = origin("aaa.example");
        let origin_b = origin("bbb.example");
        let non_isolated = WebExposedIsolationInfo::create_non_isolated();
        let isolated_a = WebExposedIsolationInfo::create_isolated(&origin_a);
        let isolated_b = WebExposedIsolationInfo::create_isolated(&origin_b);
        let app_a = WebExposedIsolationInfo::create_isolated_application(&origin_a);
        let app_b = WebExposedIsolationInfo::create_isolated_application(&origin_b);
        let opt_empty: Option<&WebExposedIsolationInfo> = None;
        let opt_non = Some(&non_isolated);
        let opt_a = Some(&isolated_a);
        let opt_app_a = Some(&app_a);

        // Empty optional against a range of values.
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty,
            Some(&non_isolated)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty,
            Some(&isolated_a)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty,
            Some(&app_a)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&non_isolated),
            opt_empty
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&isolated_a),
            opt_empty
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&app_a),
            opt_empty
        ));

        // Non-isolated optional against a range of values.
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_non,
            Some(&non_isolated)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_non,
            Some(&isolated_a)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_non,
            Some(&app_a)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&non_isolated),
            opt_non
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&isolated_a),
            opt_non
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&app_a),
            opt_non
        ));

        // Isolated optional against a range of values.
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a,
            Some(&non_isolated)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_a,
            Some(&isolated_a)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a,
            Some(&isolated_b)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a,
            Some(&app_a)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&non_isolated),
            opt_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&isolated_a),
            opt_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&isolated_b),
            opt_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&app_a),
            opt_a
        ));

        // Isolated application optional against a range of values.
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a,
            Some(&non_isolated)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a,
            Some(&isolated_a)
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a,
            Some(&app_a)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a,
            Some(&app_b)
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&non_isolated),
            opt_app_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&isolated_a),
            opt_app_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            Some(&app_a),
            opt_app_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            Some(&app_b),
            opt_app_a
        ));

        // Comparisons between optionals.
        let opt_b = Some(&isolated_b);
        let opt_app_b = Some(&app_b);
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty, opt_empty
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty, opt_non
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty, opt_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_empty, opt_app_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_non, opt_empty
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_non, opt_non
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_non, opt_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_non, opt_app_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_a, opt_empty
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a, opt_non
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_a, opt_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a, opt_b
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_b, opt_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_a, opt_app_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a, opt_empty
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a, opt_non
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a, opt_a
        ));
        assert!(WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a, opt_app_a
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_a, opt_app_b
        ));
        assert!(!WebExposedIsolationInfo::are_compatible_optional(
            opt_app_b, opt_app_a
        ));
    }

    #[test]
    fn display_output() {
        let non_isolated = WebExposedIsolationInfo::create_non_isolated();
        assert_eq!(non_isolated.to_string(), "{}");
        let origin_a = origin("aaa.example");
        let isolated_a = WebExposedIsolationInfo::create_isolated(&origin_a);
        assert_eq!(isolated_a.to_string(), "{https://aaa.example}");
        let app_a = WebExposedIsolationInfo::create_isolated_application(&origin_a);
        assert_eq!(app_a.to_string(), "{https://aaa.example (application)}");
    }

    #[derive(Default)]
    struct Recorder {
        is_isolated: Option<bool>,
        origin: Option<Vec<u8>>,
        is_isolated_application: Option<bool>,
    }

    impl WebExposedIsolationInfoTraceProto for Recorder {
        fn set_is_isolated(&mut self, is_isolated: bool) {
            self.is_isolated = Some(is_isolated);
        }
        fn set_origin(&mut self, origin: &[u8]) {
            self.origin = Some(origin.to_vec());
        }
        fn set_is_isolated_application(&mut self, is_isolated_application: bool) {
            self.is_isolated_application = Some(is_isolated_application);
        }
    }

    #[test]
    fn write_into_trace_records_values() {
        let mut recorder = Recorder::default();
        WebExposedIsolationInfo::create_non_isolated().write_into_trace(&mut recorder);
        assert_eq!(recorder.is_isolated, Some(false));
        assert_eq!(recorder.origin, None);
        assert_eq!(recorder.is_isolated_application, Some(false));

        let mut recorder = Recorder::default();
        let app = WebExposedIsolationInfo::create_isolated_application(&origin("aaa.example"));
        app.write_into_trace(&mut recorder);
        assert_eq!(recorder.is_isolated, Some(true));
        assert_eq!(
            recorder.origin.as_deref(),
            Some(&b"https://aaa.example"[..])
        );
        assert_eq!(recorder.is_isolated_application, Some(true));
    }
}
