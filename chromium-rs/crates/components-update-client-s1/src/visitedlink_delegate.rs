// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visitedlink/browser/visitedlink_delegate.h`, an
//! interface. The implementations are in other files.

use std::rc::Rc;

use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `VisitedLinkDelegate::URLEnumerator`. It is shared with `Rc`, so its methods
/// take `&self`.
pub trait UrlEnumerator {
    /// Called for each URL in the table.
    fn on_url(&self, url: &GURL);

    /// Called once when the enumeration is complete.
    fn on_complete(&self, success: bool);
}

/// `VisitedLinkDelegate::VisitedLinkEnumerator`. It is shared with `Rc`, so its
/// methods take `&self`.
pub trait VisitedLinkEnumerator {
    /// Called for each visited link, with its top level site and frame origin.
    fn on_visited_link(
        &self,
        link_url: &GURL,
        top_level_site: &SchemefulSite,
        frame_origin: &Origin,
    );

    /// Called once when the enumeration is complete.
    fn on_visited_link_complete(&self, success: bool);
}

/// `VisitedLinkDelegate`.
pub trait VisitedLinkDelegate {
    /// Rebuilds the table, and calls `enumerator` with each URL in it.
    fn rebuild_table(&self, enumerator: Rc<dyn UrlEnumerator>);

    /// Builds the visited link table, and calls `enumerator` with each link.
    fn build_visited_link_table(&self, enumerator: Rc<dyn VisitedLinkEnumerator>);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::Url;

    use super::*;

    #[derive(Default)]
    struct Recorder {
        urls: RefCell<Vec<String>>,
        complete: RefCell<Vec<bool>>,
        links: RefCell<usize>,
        link_complete: RefCell<Vec<bool>>,
    }

    impl UrlEnumerator for Recorder {
        fn on_url(&self, url: &GURL) {
            self.urls
                .borrow_mut()
                .push(String::from_utf8_lossy(url.spec()).into_owned());
        }

        fn on_complete(&self, success: bool) {
            self.complete.borrow_mut().push(success);
        }
    }

    impl VisitedLinkEnumerator for Recorder {
        fn on_visited_link(
            &self,
            _link_url: &GURL,
            _top_level_site: &SchemefulSite,
            _frame_origin: &Origin,
        ) {
            *self.links.borrow_mut() += 1;
        }

        fn on_visited_link_complete(&self, success: bool) {
            self.link_complete.borrow_mut().push(success);
        }
    }

    /// A delegate with one URL and one link, as a table would give.
    struct OneLinkDelegate;

    impl VisitedLinkDelegate for OneLinkDelegate {
        fn rebuild_table(&self, enumerator: Rc<dyn UrlEnumerator>) {
            enumerator.on_url(&url_parse_s1::gurl("https://a.example/"));
            enumerator.on_complete(true);
        }

        fn build_visited_link_table(&self, enumerator: Rc<dyn VisitedLinkEnumerator>) {
            let link = url_parse_s1::gurl("https://a.example/page");
            let deps = Url::default();
            let graph = RuleList::new(&["example"], &[]);
            let site = SchemefulSite::from_url(&deps, &graph, &link);
            let origin = Origin::create(&deps, &link);
            enumerator.on_visited_link(&link, &site, &origin);
            enumerator.on_visited_link_complete(false);
        }
    }

    #[test]
    fn rebuild_table_reports_urls_then_completion() {
        let recorder = Rc::new(Recorder::default());
        OneLinkDelegate.rebuild_table(recorder.clone());
        assert_eq!(*recorder.urls.borrow(), vec!["https://a.example/"]);
        assert_eq!(*recorder.complete.borrow(), vec![true]);
    }

    #[test]
    fn build_table_reports_links_then_completion() {
        let recorder = Rc::new(Recorder::default());
        OneLinkDelegate.build_visited_link_table(recorder.clone());
        assert_eq!(*recorder.links.borrow(), 1);
        assert_eq!(*recorder.link_complete.borrow(), vec![false]);
    }
}
