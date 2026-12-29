// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/actor_login/actor_login_frame_util.{h,cc}`:
//! `actor_login`.
//!
//! The C++ `SameDomainOrHost` uses the built-in public suffix list. Here the
//! list is an argument (`graph`), as in `net-base-s1`, because the built-in
//! list is not in the source tree of any crate.

use components_password_manager_s5::password_manager_driver::PasswordManagerDriver;
use net_base_s1::registry_controlled_domain::{
    same_domain_or_host_for_origins, PrivateRegistryFilter, SuffixSet,
};
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The frame queries that the fill check needs from a driver.
///
/// Every `PasswordManagerDriver` implements this trait (see below). Tests can
/// implement it with a small fake, without the other driver methods.
pub trait FrameContext {
    /// `IsNestedWithinFencedFrame()`.
    fn is_nested_within_fenced_frame(&self) -> bool;
    /// `GetLastCommittedOrigin()`.
    fn get_last_committed_origin(&self) -> &Origin;
    /// `HasCrossOriginAncestor()`.
    fn has_cross_origin_ancestor(&self) -> bool;
    /// `IsInPrimaryMainFrame()`.
    fn is_in_primary_main_frame(&self) -> bool;
    /// `IsDirectChildOfPrimaryMainFrame()`.
    fn is_direct_child_of_primary_main_frame(&self) -> bool;
}

impl<T: PasswordManagerDriver> FrameContext for T {
    fn is_nested_within_fenced_frame(&self) -> bool {
        PasswordManagerDriver::is_nested_within_fenced_frame(self)
    }

    fn get_last_committed_origin(&self) -> &Origin {
        PasswordManagerDriver::get_last_committed_origin(self)
    }

    fn has_cross_origin_ancestor(&self) -> bool {
        PasswordManagerDriver::has_cross_origin_ancestor(self)
    }

    fn is_in_primary_main_frame(&self) -> bool {
        PasswordManagerDriver::is_in_primary_main_frame(self)
    }

    fn is_direct_child_of_primary_main_frame(&self) -> bool {
        PasswordManagerDriver::is_direct_child_of_primary_main_frame(self)
    }
}

/// `actor_login::IsFormOriginSupported`: whether `form_origin` is the same
/// domain or host as `main_frame_origin`, with private registries included.
pub fn is_form_origin_supported<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    form_origin: &Origin,
    main_frame_origin: &Origin,
) -> bool {
    same_domain_or_host_for_origins(
        deps,
        graph,
        form_origin,
        main_frame_origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    )
}

/// `actor_login::IsValidFrameAndOriginToFill` for the flags. A frame is
/// eligible when it is not nested in a fenced frame, its origin is supported,
/// and it is the primary main frame, a direct child of it, or a frame without
/// cross-origin ancestors.
#[allow(clippy::too_many_arguments)]
pub fn is_valid_frame_and_origin_to_fill<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    frame_origin: &Origin,
    main_frame_origin: &Origin,
    is_nested_within_fenced_frame: bool,
    is_in_primary_main_frame: bool,
    is_direct_child: bool,
    has_cross_origin_ancestor: bool,
) -> bool {
    if is_nested_within_fenced_frame {
        // Fenced frames should not be filled.
        return false;
    }
    if !is_form_origin_supported(deps, graph, frame_origin, main_frame_origin) {
        return false;
    }
    // The frame context is fillable if it is the primary main frame, a direct
    // child of it, or a frame without a cross-origin ancestor.
    !has_cross_origin_ancestor || is_in_primary_main_frame || is_direct_child
}

/// `actor_login::IsValidFrameAndOriginToFill(driver, main_frame_origin)`. Returns
/// false when `driver` is `None`.
///
/// The Linux branch is used: `has_cross_origin_ancestor` comes from the driver.
/// `is_direct_child_of_primary_main_frame` is asked only when the frame has a
/// cross-origin ancestor and is not the primary main frame.
pub fn is_valid_frame_and_origin_to_fill_for_driver<D: UrlFunctions, F: FrameContext>(
    deps: &D,
    graph: &dyn SuffixSet,
    driver: Option<&F>,
    main_frame_origin: &Origin,
) -> bool {
    let Some(driver) = driver else {
        return false;
    };
    if driver.is_nested_within_fenced_frame() {
        // Fenced frames should not be filled.
        return false;
    }
    let frame_origin = driver.get_last_committed_origin();
    if !is_form_origin_supported(deps, graph, frame_origin, main_frame_origin) {
        return false;
    }
    let has_cross_origin_ancestor = driver.has_cross_origin_ancestor();
    let is_in_primary_main_frame = driver.is_in_primary_main_frame();
    // Short-circuit: ask about the direct child only when it can matter.
    let is_direct_child = has_cross_origin_ancestor
        && !is_in_primary_main_frame
        && driver.is_direct_child_of_primary_main_frame();
    is_valid_frame_and_origin_to_fill(
        deps,
        graph,
        frame_origin,
        main_frame_origin,
        /*is_nested_within_fenced_frame=*/ false,
        is_in_primary_main_frame,
        is_direct_child,
        has_cross_origin_ancestor,
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};

    use super::*;

    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    fn graph() -> RuleList {
        RuleList::new(&["com", "org"], &[])
    }

    /// A driver fake with the answers of the C++ mock, and a call counter per
    /// method.
    struct MockFrame {
        origin: Origin,
        nested_in_fenced: bool,
        in_primary: bool,
        direct_child: bool,
        cross_origin_ancestor: bool,
        calls_direct_child: Cell<u32>,
        calls_nested: Cell<u32>,
        calls_origin: Cell<u32>,
        calls_cross: Cell<u32>,
        calls_primary: Cell<u32>,
    }

    impl MockFrame {
        fn new(origin: Origin) -> Self {
            Self {
                origin,
                nested_in_fenced: false,
                in_primary: false,
                direct_child: false,
                cross_origin_ancestor: false,
                calls_direct_child: Cell::new(0),
                calls_nested: Cell::new(0),
                calls_origin: Cell::new(0),
                calls_cross: Cell::new(0),
                calls_primary: Cell::new(0),
            }
        }
    }

    impl FrameContext for MockFrame {
        fn is_nested_within_fenced_frame(&self) -> bool {
            self.calls_nested.set(self.calls_nested.get() + 1);
            self.nested_in_fenced
        }

        fn get_last_committed_origin(&self) -> &Origin {
            self.calls_origin.set(self.calls_origin.get() + 1);
            &self.origin
        }

        fn has_cross_origin_ancestor(&self) -> bool {
            self.calls_cross.set(self.calls_cross.get() + 1);
            self.cross_origin_ancestor
        }

        fn is_in_primary_main_frame(&self) -> bool {
            self.calls_primary.set(self.calls_primary.get() + 1);
            self.in_primary
        }

        fn is_direct_child_of_primary_main_frame(&self) -> bool {
            self.calls_direct_child
                .set(self.calls_direct_child.get() + 1);
            self.direct_child
        }
    }

    #[test]
    fn is_form_origin_supported_same_or_sub_domain() {
        let main = origin("https://example.com");
        let deps = Url::default();
        let rules = graph();
        assert!(is_form_origin_supported(
            &deps,
            &rules,
            &origin("https://example.com"),
            &main
        ));
        assert!(is_form_origin_supported(
            &deps,
            &rules,
            &origin("https://login.example.com"),
            &main
        ));
        assert!(is_form_origin_supported(
            &deps,
            &rules,
            &origin("https://sub.login.example.com"),
            &main
        ));
        assert!(!is_form_origin_supported(
            &deps,
            &rules,
            &origin("https://notexample.com"),
            &main
        ));
        assert!(!is_form_origin_supported(
            &deps,
            &rules,
            &Origin::new(),
            &main
        ));
    }

    #[test]
    fn is_valid_frame_and_origin_to_fill_explicit_params() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let same_domain = origin("https://login.example.com");
        let cross_site = origin("https://other.com");
        let check = |frame: &Origin, nested, primary, direct, cross| {
            is_valid_frame_and_origin_to_fill(
                &deps, &rules, frame, &main, nested, primary, direct, cross,
            )
        };
        // Primary main frame.
        assert!(check(&main, false, true, false, false));
        // Direct child, with or without a cross-origin ancestor.
        assert!(check(&same_domain, false, false, true, false));
        assert!(check(&same_domain, false, false, true, true));
        // Nested frame without a cross-origin ancestor.
        assert!(check(&same_domain, false, false, false, false));
        // Nested frame with a cross-origin ancestor is rejected.
        assert!(!check(&same_domain, false, false, false, true));
        // Fenced frame is rejected.
        assert!(!check(&main, true, true, false, false));
        // Unsupported origin is rejected.
        assert!(!check(&cross_site, false, true, false, false));
    }

    #[test]
    fn driver_none_is_rejected() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        assert!(
            !is_valid_frame_and_origin_to_fill_for_driver::<_, MockFrame>(
                &deps, &rules, None, &main
            )
        );
    }

    #[test]
    fn driver_primary_main_frame_does_not_ask_for_direct_child() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let mut frame = MockFrame::new(main.clone());
        frame.in_primary = true;
        assert!(is_valid_frame_and_origin_to_fill_for_driver(
            &deps,
            &rules,
            Some(&frame),
            &main
        ));
        assert_eq!(frame.calls_nested.get(), 1);
        assert_eq!(frame.calls_direct_child.get(), 0);
    }

    #[test]
    fn driver_fenced_frame_is_rejected_without_other_queries() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let mut frame = MockFrame::new(main.clone());
        frame.nested_in_fenced = true;
        assert!(!is_valid_frame_and_origin_to_fill_for_driver(
            &deps,
            &rules,
            Some(&frame),
            &main
        ));
        assert_eq!(frame.calls_origin.get(), 0);
        assert_eq!(frame.calls_primary.get(), 0);
        assert_eq!(frame.calls_cross.get(), 0);
    }

    #[test]
    fn driver_unsupported_origin_is_rejected_without_other_queries() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let frame = MockFrame::new(origin("https://other.com"));
        assert!(!is_valid_frame_and_origin_to_fill_for_driver(
            &deps,
            &rules,
            Some(&frame),
            &main
        ));
        assert_eq!(frame.calls_origin.get(), 1);
        assert_eq!(frame.calls_primary.get(), 0);
        assert_eq!(frame.calls_cross.get(), 0);
    }

    #[test]
    fn driver_direct_child_with_cross_origin_ancestor_is_allowed() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let mut frame = MockFrame::new(origin("https://login.example.com"));
        frame.direct_child = true;
        frame.cross_origin_ancestor = true;
        assert!(is_valid_frame_and_origin_to_fill_for_driver(
            &deps,
            &rules,
            Some(&frame),
            &main
        ));
        assert_eq!(frame.calls_direct_child.get(), 1);
    }

    #[test]
    fn driver_nested_frame_with_cross_origin_ancestor_is_rejected() {
        let deps = Url::default();
        let rules = graph();
        let main = origin("https://example.com");
        let mut frame = MockFrame::new(origin("https://login.example.com"));
        frame.direct_child = false;
        frame.cross_origin_ancestor = true;
        assert!(!is_valid_frame_and_origin_to_fill_for_driver(
            &deps,
            &rules,
            Some(&frame),
            &main
        ));
        assert_eq!(frame.calls_direct_child.get(), 1);
    }
}
