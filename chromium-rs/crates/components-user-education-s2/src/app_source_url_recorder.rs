// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ukm/app_source_url_recorder.h` and `.cc`.
//!
//! The C++ checks the global `base::FeatureList`. Here the feature list is a
//! parameter of the functions that check `kUkmAppLogging`. The C++ global
//! recorder is `ukm_recorder::get()`, which returns `None` when no recorder is
//! set on this thread.

use chromium_base::feature::{Feature, FeatureList};
use services_metrics_s1::ukm_source_id::{
    convert_to_source_id, get_source_id_type, SourceId, SourceIdType, INVALID_SOURCE_ID,
};
use services_network_s8::metrics::public::cpp::ukm_recorder::{self, AppType};
use std::sync::atomic::{AtomicI32, Ordering};
use url_s2::gurl::GURL;

/// `ukm::kUkmAppLogging`: whether the URLs of apps are sent to the recorder.
pub static K_UKM_APP_LOGGING: Feature = Feature {
    name: "UkmAppLogging",
    enabled_by_default: true,
};

/// `base::AtomicSequenceNumber` of `ukm::AssignNewAppId()`.
static APP_ID_SEQUENCE: AtomicI32 = AtomicI32::new(0);

/// `ukm::AssignNewAppId()`: a new SourceId of the app type. The first one has
/// the value 1.
fn assign_new_app_id() -> SourceId {
    let previous = APP_ID_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    convert_to_source_id(i64::from(previous) + 1, SourceIdType::AppId)
}

/// `ukm::AppSourceUrlRecorder`: gives apps a SourceId and a URL, for UKM.
pub struct AppSourceUrlRecorder;

impl AppSourceUrlRecorder {
    /// `GetURLForChromeApp()`.
    pub fn get_url_for_chrome_app(app_id: &str) -> GURL {
        url_parse_s1::gurl(&format!("app://{app_id}"))
    }

    /// `GetSourceIdForArcPackageName()`.
    pub fn get_source_id_for_arc_package_name(
        package_name: &str,
        features: &FeatureList,
    ) -> SourceId {
        debug_assert!(!package_name.is_empty());
        Self::get_source_id_for_url(
            &Self::get_url_for_arc_package_name(package_name),
            AppType::Arc,
            features,
        )
    }

    /// `GetURLForArcPackageName()`.
    pub fn get_url_for_arc_package_name(package_name: &str) -> GURL {
        url_parse_s1::gurl(&format!("app://{package_name}"))
    }

    /// `GetSourceIdForPWA()`.
    pub fn get_source_id_for_pwa(url: &GURL, features: &FeatureList) -> SourceId {
        Self::get_source_id_for_url(url, AppType::PWA, features)
    }

    /// `GetURLForPWA()`: a web app's URL is its own URL.
    pub fn get_url_for_pwa(url: &GURL) -> GURL {
        url.clone()
    }

    /// `GetURLForBorealis()`.
    pub fn get_url_for_borealis(app: &str) -> GURL {
        url_parse_s1::gurl(&format!("app://borealis/{app}"))
    }

    /// `GetURLForCrostini()`.
    pub fn get_url_for_crostini(desktop_id: &str, app_name: &str) -> GURL {
        url_parse_s1::gurl(&format!("app://{desktop_id}/{app_name}"))
    }

    /// `GetSourceIdForUrl()`. Returns the invalid SourceId when no recorder is
    /// set on this thread. Otherwise the URL is sent to the recorder, if
    /// `kUkmAppLogging` is enabled.
    pub fn get_source_id_for_url(
        url: &GURL,
        app_type: AppType,
        features: &FeatureList,
    ) -> SourceId {
        let Some(recorder) = ukm_recorder::get() else {
            return INVALID_SOURCE_ID;
        };
        let source_id = assign_new_app_id();
        if features.is_enabled(&K_UKM_APP_LOGGING) {
            recorder.update_app_url(source_id, url, app_type);
        }
        source_id
    }

    /// `MarkSourceForDeletion()`. A SourceId that is not an app's is a
    /// debug-build failure, as `DLOG(FATAL)` is; the release build ignores it.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `source_id` is not an app's SourceId.
    pub fn mark_source_for_deletion(source_id: SourceId) {
        if get_source_id_type(source_id) != SourceIdType::AppId {
            debug_assert!(
                false,
                "AppSourceUrlRecorder::MarkSourceForDeletion invoked on non-APP_ID type SourceId: {source_id}"
            );
            return;
        }
        if let Some(recorder) = ukm_recorder::get() {
            recorder.mark_source_for_deletion(source_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{Observer, UkmRecorder};
    use services_tracing_s4::ukm_source::NavigationData;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// Records the URLs that the app recorder sends, by SourceId, in the order
    /// they were sent. It stands in for `ukm::TestAutoSetUkmRecorder`.
    #[derive(Default)]
    struct TestRecorder {
        observers: ObserverList<dyn Observer>,
        urls_by_source: RefCell<BTreeMap<SourceId, Vec<GURL>>>,
    }

    impl UkmRecorder for TestRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, _entry: Box<UkmEntry>) {}
        fn record_web_dx_features(
            &self,
            _source_id: SourceId,
            _features: &std::collections::BTreeSet<i32>,
            _max_feature_value: usize,
        ) {
        }
        fn update_source_url(&self, source_id: SourceId, url: &GURL) {
            self.urls_by_source
                .borrow_mut()
                .entry(source_id)
                .or_default()
                .push(url.clone());
        }
        fn update_app_url(&self, source_id: SourceId, url: &GURL, _app_type: AppType) {
            self.urls_by_source
                .borrow_mut()
                .entry(source_id)
                .or_default()
                .push(url.clone());
        }
        fn record_navigation(&self, _source_id: SourceId, _navigation_data: &NavigationData) {}
        fn mark_source_for_deletion(&self, _source_id: SourceId) {}
    }

    /// Installs a `TestRecorder` on this thread for the test, and removes it
    /// when the test ends.
    struct InstalledRecorder {
        recorder: Rc<TestRecorder>,
    }

    impl InstalledRecorder {
        fn new() -> Self {
            let recorder = Rc::new(TestRecorder::default());
            let as_dyn: Rc<dyn UkmRecorder> = recorder.clone();
            ukm_recorder::set_delegating_recorder(Some(as_dyn));
            Self { recorder }
        }
    }

    impl Drop for InstalledRecorder {
        fn drop(&mut self) {
            ukm_recorder::set_delegating_recorder(None);
        }
    }

    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&K_UKM_APP_LOGGING, true);
        features
    }

    #[test]
    fn check_arc_package_name() {
        let installed = InstalledRecorder::new();
        let package_name = "com.google.play";
        let id = AppSourceUrlRecorder::get_source_id_for_arc_package_name(
            package_name,
            &enabled_features(),
        );
        let expected_url = url_parse_s1::gurl(&format!("app://{package_name}"));
        let sources = installed.recorder.urls_by_source.borrow();
        assert_eq!(sources.len(), 1);
        assert_ne!(INVALID_SOURCE_ID, id);
        let urls = sources.get(&id);
        assert!(urls.is_some());
        let urls = urls.cloned().unwrap_or_default();
        assert_eq!(urls.first(), Some(&expected_url));
        assert_eq!(urls.len(), 1);
    }

    #[test]
    fn check_pwa() {
        let installed = InstalledRecorder::new();
        let url = url_parse_s1::gurl("https://pwa_example_url.com");
        let id = AppSourceUrlRecorder::get_source_id_for_pwa(&url, &enabled_features());
        let sources = installed.recorder.urls_by_source.borrow();
        assert_eq!(sources.len(), 1);
        assert_ne!(INVALID_SOURCE_ID, id);
        let urls = sources.get(&id).cloned().unwrap_or_default();
        assert_eq!(urls.first(), Some(&url));
        assert_eq!(urls.len(), 1);
    }

    #[test]
    fn no_recorder_gives_the_invalid_source_id() {
        assert_eq!(
            AppSourceUrlRecorder::get_source_id_for_pwa(
                &url_parse_s1::gurl("https://a.example/"),
                &enabled_features()
            ),
            INVALID_SOURCE_ID
        );
    }

    #[test]
    fn urls_of_apps() {
        assert_eq!(
            AppSourceUrlRecorder::get_url_for_chrome_app("abc").spec(),
            b"app://abc"
        );
        assert_eq!(
            AppSourceUrlRecorder::get_url_for_borealis("game").spec(),
            b"app://borealis/game"
        );
        assert_eq!(
            AppSourceUrlRecorder::get_url_for_crostini("desk", "term").spec(),
            b"app://desk/term"
        );
    }
}
