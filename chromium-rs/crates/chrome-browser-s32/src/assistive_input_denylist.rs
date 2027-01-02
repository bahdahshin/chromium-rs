// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/assistive_input_denylist.h` and
//! `.cc`.
//!
//! The C++ `IsSubDomain` uses the global public suffix list. Here the graph is
//! given to [`AssistiveInputDenylist::new`], and passed on to `is_sub_domain`.

use std::rc::Rc;

use net_base_s1::registry_controlled_domain::SuffixSet;
use url_s2::gurl::GURL;

use crate::url_utils::{has_file_extension, is_sub_domain, is_sub_domain_with_path_prefix};

/// The default denylist of domains that will turn off autocorrect and multi
/// word suggestions.
const DEFAULT_DOMAIN_DENYLIST: &[&str] = &[
    "amazon",
    "b.corp.google",
    "buganizer.corp.google",
    "cider.corp.google",
    "classroom.google",
    "desmos",
    "docs.google",
    "facebook",
    "instagram",
    "mail.google",
    "outlook.live",
    "outlook.office",
    "quizlet",
    "reddit",
    "web.skype",
    "teams.microsoft",
    "twitter",
    "whatsapp",
    "youtube",
];

/// Exceptions where the features are enabled.
const ALLOWED_DOMAINS_WITH_PATHS: &[(&str, &str)] = &[("mail.google", "/chat")];

/// The default file extensions that turn off the features.
const DEFAULT_FILE_EXTENSION_DENYLIST: &[&str] = &["pdf"];

/// Determines if assistive inputs should be enabled or disabled for a
/// particular input field. A denylist is made up of a list of urls where
/// assistive features should NOT show.
pub struct AssistiveInputDenylist {
    /// The public suffix graph that the sub-domain checks use.
    graph: Rc<dyn SuffixSet>,
}

impl AssistiveInputDenylist {
    /// Creates a denylist whose sub-domain checks use `graph`.
    pub fn new(graph: Rc<dyn SuffixSet>) -> Self {
        Self { graph }
    }

    /// Is the url given found in the denylist?
    pub fn contains(&self, url: &GURL) -> bool {
        let graph: &dyn SuffixSet = self.graph.as_ref();
        (matches_sub_domain_from_default_list(graph, url)
            // Used to allow specific paths on a top level domain that has been
            // denied (for example, "mail.google.com/chat").
            && !allowed_sub_domain_with_path_prefix(graph, url))
            || matches_file_extension_from_default_list(url)
    }
}

fn matches_sub_domain_from_default_list(graph: &dyn SuffixSet, url: &GURL) -> bool {
    DEFAULT_DOMAIN_DENYLIST
        .iter()
        .any(|domain| is_sub_domain(graph, url, domain))
}

fn allowed_sub_domain_with_path_prefix(graph: &dyn SuffixSet, url: &GURL) -> bool {
    ALLOWED_DOMAINS_WITH_PATHS
        .iter()
        .any(|(domain, path_prefix)| {
            is_sub_domain_with_path_prefix(graph, url, domain, path_prefix)
        })
}

fn matches_file_extension_from_default_list(url: &GURL) -> bool {
    DEFAULT_FILE_EXTENSION_DENYLIST
        .iter()
        .any(|extension| has_file_extension(url, extension))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;

    /// The public suffixes that these tests need, from the public suffix list
    /// (`effective_tld_names.dat`). The full list is not in a crate.
    fn denylist() -> AssistiveInputDenylist {
        let graph = RuleList::new(
            &["com", "org", "uk", "co.uk", "au", "com.au", "jp", "co.jp"],
            &[],
        );
        AssistiveInputDenylist::new(Rc::new(graph))
    }

    fn g(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn contains() {
        let denylist = denylist();
        for spec in [
            "https://amazon.com",
            "https://b.corp.google.com",
            "https://buganizer.corp.google.com",
            "https://cider.corp.google.com",
            "https://classroom.google.com",
            "https://desmos.com",
            "https://docs.google.com",
            "https://facebook.com",
            "https://instagram.com",
            "https://outlook.live.com",
            "https://outlook.office.com",
            "https://quizlet.com",
            "https://reddit.com",
            "https://teams.microsoft.com",
            "https://twitter.com",
            "https://whatsapp.com",
            "https://www.youtube.com",
            "https://b.corp.google.com/134",
            "https://docs.google.com/document/d/documentId/edit",
            "https://amazon.com.au",
            "https://amazon.com.au/gp/new-releases",
            "http://smile.amazon.com",
            "http://www.abc.smile.amazon.com.au/abc+com+au/some/other/text",
            "http://www.irs.gove/file.pdf",
            "file:///home/chronos/user/file.pdf",
        ] {
            assert!(denylist.contains(&g(spec)), "{spec} should be denied");
        }
    }

    #[test]
    fn does_not_contain() {
        let denylist = denylist();
        for spec in [
            "",
            "http://",
            "http://abc.com",
            "http://abc.com/amazon+com",
            "http://amazon",
            "http://amazon/test",
            "http://amazon.domain.com",
            "http://smile.amazon.foo.com",
            "http://my.own.quizlet.uniquie.co.uk/testing",
            "http://sites.google.com/view/e14s-test",
            "http://amazon/com/test",
            "http://not-amazon.com/test",
            "http://.com/test",
            "http://somesite.pdf.specialviewer.com",
        ] {
            assert!(!denylist.contains(&g(spec)), "{spec} should not be denied");
        }
    }
}
