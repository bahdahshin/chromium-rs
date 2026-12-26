// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_recorder.{h,cc}`.
//!
//! `UkmRecorder` is an abstract class in C++. Here it is the trait
//! [`UkmRecorder`]. The C++ class owns a `base::ObserverList`. The trait gives
//! the list with [`UkmRecorder::observers`], and the implementation stores it.
//!
//! The C++ global `DelegatingUkmRecorder::Get()` is in
//! `services/metrics/public/cpp/delegating_ukm_recorder.h`, which no crate
//! ports. The port keeps the current recorder per thread, with
//! [`set_delegating_recorder`]. [`get`] returns it.
//!
//! The C++ static functions that take a `base::PassKey<T>` are here without the
//! key. The key only restricts which C++ classes may call them, and Rust has
//! no matching type for those classes. Overloads that differ only by their
//! key are one function here.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::Feature;
use chromium_base::observers::ObserverList;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use net_base_s1::url_util::is_canonicalized_host_compliant;
use services_metrics_s1::ukm_source_id::{
    assign_new_source_id, SourceId, SourceIdObj, SourceIdType, Type,
};
use services_tracing_s4::ukm_source::NavigationData;
use url_parse_s1::gurl as parse_gurl;
use url_s2::gurl::GURL;

/// `ukm::kUkmFeature`. This feature controls whether UkmService should be
/// created.
pub const UKM_FEATURE: Feature = Feature {
    name: "Ukm",
    enabled_by_default: true,
};

/// `ukm::AppType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppType {
    Arc,
    PWA,
    Extension,
    ChromeApp,
    Crostini,
    Borealis,
}

/// `UkmRecorder::Observer`. Currently used for AppKM on ChromeOS only.
pub trait Observer {
    /// `OnStartingShutdown`. Can be used to save some metrics locally before
    /// shutting down. Do not call blocking methods here, as this might
    /// significantly increase the shutdown time. Do not use async methods, as
    /// there is no guarantee the `UkmRecorder` will still be there.
    fn on_starting_shutdown(&self);
}

/// `ukm::UkmRecorder`: the interface for recording UKM.
///
/// The methods that the C++ declares private, and that only friends call, are
/// public trait methods here. They are documented as such.
pub trait UkmRecorder {
    /// The `observers_` member of the C++ class.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    /// `AddEntry`. Adds an entry to the UkmEntry list.
    fn add_entry(&self, entry: Box<UkmEntry>);

    /// `RecordWebDXFeatures`. Associates web feature usage data with the
    /// `UkmSource` keyed by `source_id`. The effects are additive.
    fn record_web_dx_features(
        &self,
        source_id: SourceId,
        features: &BTreeSet<i32>,
        max_feature_value: usize,
    );

    /// `SetSamplingForTesting`. Controls sampling for testing purposes.
    /// Sampling is 1-in-N (N == rate).
    fn set_sampling_for_testing(&self, _rate: i32) {}

    /// `UpdateSourceURL`. Associates the SourceId with a URL. Private in C++,
    /// and called by the friends and by the static functions of this module.
    fn update_source_url(&self, source_id: SourceId, url: &GURL);

    /// `UpdateAppURL`. Associates the SourceId with an app URL for APP_ID
    /// sources. Private in C++.
    fn update_app_url(&self, source_id: SourceId, url: &GURL, app_type: AppType);

    /// `RecordNavigation`. Associates navigation data with the `UkmSource`
    /// keyed by `source_id`. Private in C++.
    fn record_navigation(&self, source_id: SourceId, navigation_data: &NavigationData);

    /// `MarkSourceForDeletion`. Marks a source as no longer needed to keep
    /// alive in memory. Private in C++.
    fn mark_source_for_deletion(&self, source_id: SourceId);

    /// `UkmRecorder::NotifyStartShutdown`. Calls `OnStartingShutdown` on each
    /// observer.
    fn notify_start_shutdown(&self) {
        self.observers()
            .notify(|observer| observer.on_starting_shutdown());
    }

    /// `UkmRecorder::AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// `UkmRecorder::RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `UkmRecorder::RecordOtherURL`. Protected in C++.
    fn record_other_url(&self, source_id: SourceIdObj, url: &GURL) {
        self.update_source_url(source_id.to_int64(), url);
    }

    /// `UkmRecorder::RecordAppURL`. Protected in C++.
    fn record_app_url(&self, source_id: SourceIdObj, url: &GURL, app_type: AppType) {
        self.update_app_url(source_id.to_int64(), url, app_type);
    }
}

thread_local! {
    static DELEGATING_RECORDER: RefCell<Option<Rc<dyn UkmRecorder>>> =
        const { RefCell::new(None) };
}

/// Sets the recorder that [`get`] returns on this thread. This replaces the
/// C++ `DelegatingUkmRecorder`, which is not ported.
pub fn set_delegating_recorder(recorder: Option<Rc<dyn UkmRecorder>>) {
    DELEGATING_RECORDER.with(|slot| *slot.borrow_mut() = recorder);
}

/// `UkmRecorder::Get`. Returns the recorder of this thread, or `None` if none
/// was set. The C++ returns `DelegatingUkmRecorder::Get()`.
pub fn get() -> Option<Rc<dyn UkmRecorder>> {
    DELEGATING_RECORDER.with(|slot| slot.borrow().clone())
}

/// `UkmRecorder::GetNewSourceID`. Returns a new SourceId, unique for the
/// duration of a browser session.
pub fn get_new_source_id() -> SourceId {
    assign_new_source_id()
}

/// `UkmRecorder::GetSourceIdFromScopeImpl`. Returns a new SourceId of `type_`
/// for `scope_url`, and updates the source URL of the recorder. If no recorder
/// is set on this thread, the URL is not recorded, and the SourceId is still
/// returned.
pub fn get_source_id_from_scope_impl(scope_url: &GURL, type_: SourceIdType) -> SourceId {
    let source_id = SourceIdObj::from_other_id(get_new_source_id(), type_).to_int64();
    if let Some(recorder) = get() {
        recorder.update_source_url(source_id, scope_url);
    }
    source_id
}

/// `UkmRecorder::GetSourceIdForPaymentAppFromScope`. Gets a new SourceId for
/// PAYMENT_APP_ID type. The C++ restricts this to `PaymentAppProviderUtil`.
pub fn get_source_id_for_payment_app_from_scope(scope_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(scope_url, Type::PaymentAppId)
}

/// `UkmRecorder::GetSourceIdForWebIdentityFromScope`. Both C++ overloads
/// (`webid::Metrics` and `IdentityProviderMetrics`) are this function.
pub fn get_source_id_for_web_identity_from_scope(provider_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(provider_url, Type::WebIdentityId)
}

/// `UkmRecorder::GetSourceIdForRedirectUrl`. The three C++ overloads, for
/// `BtmServiceImpl`, `RulesetManager` and `TabsUpdateFunction`, are this
/// function.
pub fn get_source_id_for_redirect_url(redirect_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(redirect_url, Type::RedirectId)
}

/// `UkmRecorder::GetSourceIdForBtmSite`. Gets a new SourceId of REDIRECT_ID
/// type for `site`, which must be a registrable domain.
pub fn get_source_id_for_btm_site(site: &str) -> SourceId {
    // Use REDIRECT_ID because BTM sites are bounce trackers that redirected
    // the user. Background reporting of such sites has no full URL, only the
    // eTLD+1 stored by the BTM Service.
    debug_assert!(
        is_canonicalized_host_compliant(site),
        "Invalid site: {site}"
    );
    get_source_id_from_scope_impl(&parse_gurl(&format!("http://{site}")), Type::RedirectId)
}

/// `UkmRecorder::GetSourceIdForChromeOSWebsiteURL`. Gets a new SourceId of
/// CHROMEOS_WEBSITE_ID type.
pub fn get_source_id_for_chromeos_website_url(chromeos_website_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(chromeos_website_url, Type::ChromeosWebsiteId)
}

/// `UkmRecorder::GetSourceIdForIwaUrl`. Gets a new SourceId of IWA_BUNDLE_ID
/// type.
pub fn get_source_id_for_iwa_url(iwa_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(iwa_url, Type::IwaBundleId)
}

/// `UkmRecorder::GetSourceIdForExtensionUrl`. All the C++ overloads, for the
/// extension classes that call it, are this function. The recorder verifies
/// the extension URL when it emits the record.
pub fn get_source_id_for_extension_url(extension_url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(extension_url, Type::ExtensionId)
}

/// `UkmRecorder::GetSourceIdForNotificationPermission`. Gets a new SourceId of
/// NOTIFICATION_ID type for Permission UKM events.
pub fn get_source_id_for_notification_permission(url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(url, Type::NotificationId)
}

/// `UkmRecorder::GetSourceIdForNotificationEvent`. The six C++ overloads are
/// this function.
pub fn get_source_id_for_notification_event(url: &GURL) -> SourceId {
    get_source_id_from_scope_impl(url, Type::NotificationId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_name() {
        assert_eq!(UKM_FEATURE.name, "Ukm");
    }
}
