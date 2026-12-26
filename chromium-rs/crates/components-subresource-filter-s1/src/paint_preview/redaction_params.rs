// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/common/redaction_params.h` and `.cc`.
//!
//! `net::SchemefulSite(origin)` needs the suffix graph and the URL functions, so
//! the functions that use it take them as parameters.

use std::collections::BTreeSet;

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The state of the redaction parameters, which exists only when they were set.
// `Origin`s hold a `Nonce` with a `Cell` that is filled lazily. The key order of
// `Origin` depends on the tuple first, and the set only stores origins that are
// not changed after insertion, so the lint does not apply.
#[allow(clippy::mutable_key_type)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    allowed_origins: BTreeSet<Origin>,
    allowed_sites: BTreeSet<SchemefulSite>,
}

impl State {
    /// Whether the origin allowlist contains `origin`.
    fn allowlist_contains_origin(&self, origin: &Origin) -> bool {
        self.allowed_origins.contains(origin)
    }

    /// Whether the site allowlist contains the site of `origin`.
    fn allowlist_contains_site<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        origin: &Origin,
    ) -> bool {
        !self.allowed_sites.is_empty()
            && self
                .allowed_sites
                .contains(&SchemefulSite::from_origin(deps, graph, origin))
    }
}

/// Holds the parameters of the redaction of a screenshot captured by Paint
/// Preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::mutable_key_type)]
pub struct RedactionParams {
    /// The internal state. `None` means that no redaction occurs.
    state: Option<State>,
}

impl RedactionParams {
    /// Parameters that set the origins and sites that are not redacted.
    #[allow(clippy::mutable_key_type)]
    pub fn new(allowed_origins: BTreeSet<Origin>, allowed_sites: BTreeSet<SchemefulSite>) -> Self {
        Self {
            state: Some(State {
                allowed_origins,
                allowed_sites,
            }),
        }
    }

    /// Whether an iframe with `frame_origin` should be redacted from the
    /// screenshot.
    pub fn should_redact_subframe<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        frame_origin: &Origin,
    ) -> bool {
        match &self.state {
            None => false,
            Some(state) => {
                !state.allowlist_contains_origin(frame_origin)
                    && !state.allowlist_contains_site(deps, graph, frame_origin)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};

    const EXAMPLE_ROOT: &str = "https://example.test";
    const EXAMPLE_SUB: &str = "https://www.example.test";
    const FOO_ROOT: &str = "https://foo.test";
    const FOO_SUB: &str = "https://www.foo.test";

    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    fn graph() -> RuleList {
        RuleList::new(&["test"], &[])
    }

    #[test]
    fn default_ctor() {
        let deps = Url::default();
        let graph = graph();
        let params = RedactionParams::default();
        assert!(!params.should_redact_subframe(&deps, &graph, &origin(EXAMPLE_ROOT)));
        assert!(!params.should_redact_subframe(&deps, &graph, &origin(FOO_ROOT)));
    }

    #[test]
    fn origins_filter() {
        let deps = Url::default();
        let graph = graph();
        let example_origin = origin(EXAMPLE_ROOT);
        let example_sub_origin = origin(EXAMPLE_SUB);
        let foo_origin = origin(FOO_ROOT);
        let foo_sub_origin = origin(FOO_SUB);
        let params =
            RedactionParams::new(BTreeSet::from([example_origin.clone()]), BTreeSet::new());
        assert!(!params.should_redact_subframe(&deps, &graph, &example_origin));
        assert!(params.should_redact_subframe(&deps, &graph, &example_sub_origin));
        assert!(params.should_redact_subframe(&deps, &graph, &foo_origin));
        assert!(params.should_redact_subframe(&deps, &graph, &foo_sub_origin));
    }

    #[test]
    fn sites_filter() {
        let deps = Url::default();
        let graph = graph();
        let example_origin = origin(EXAMPLE_ROOT);
        let example_sub_origin = origin(EXAMPLE_SUB);
        let foo_origin = origin(FOO_ROOT);
        let foo_sub_origin = origin(FOO_SUB);
        let site = SchemefulSite::from_origin(&deps, &graph, &example_sub_origin);
        let params = RedactionParams::new(BTreeSet::new(), BTreeSet::from([site]));
        assert!(!params.should_redact_subframe(&deps, &graph, &example_origin));
        assert!(!params.should_redact_subframe(&deps, &graph, &example_sub_origin));
        assert!(params.should_redact_subframe(&deps, &graph, &foo_origin));
        assert!(params.should_redact_subframe(&deps, &graph, &foo_sub_origin));
    }
}
