// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_info/core/merchant_trust_service.{h,cc}`.
//!
//! The service is a keyed service, so it is held in an [`Rc`]. Callbacks that
//! the optimization guide runs hold a [`Weak`] reference to it and do nothing
//! when the service is gone.
//!
//! The C++ class reads the global feature list, the global UMA histograms, the
//! global user actions and the global UKM recorder. Here they are held by the
//! service: the feature list is in [`MerchantTrustService::feature_list`], the
//! histograms are passed to [`MerchantTrustService::new`], user actions go to a
//! [`UserActionRecorder`], and the UKM recorder is passed to
//! [`MerchantTrustService::record_merchant_trust_ukm`].

use std::cell::{Cell, RefCell, RefMut};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use chromium_proto::components::commerce::core::proto::merchant_trust::MerchantTrustSignalsV2;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::hints::OptimizationType;
use chromium_proto::wire::Message;
use components_enterprise_s4::page_info_types::{MerchantData, MerchantDataCallback};
use components_omnibox_s1::optimization_guide_decision::OptimizationGuideDecision;
use components_omnibox_s1::optimization_metadata::OptimizationMetadata;
use components_optimization_guide_s7::hints_processing_util::is_valid_url_for_url_keyed_hint;
use components_optimization_guide_s8::optimization_guide_decider::OptimizationGuideDecider;
use components_speech_s1::page_info_features::{
    is_merchant_trust_without_summary_enabled, MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA,
};
use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;
use url_parse_s1::gurl as parse_gurl;
use url_s2::gurl::GURL;

use crate::merchant_trust_validation::{validate_proto, MerchantTrustStatus};

/// `page_info::MerchantFamiliarity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MerchantFamiliarity {
    NotFamiliar = 0,
    Familiar = 1,
}

impl MerchantFamiliarity {
    /// `kMaxValue`: the last entry of the enum.
    pub const MAX_VALUE: MerchantFamiliarity = MerchantFamiliarity::Familiar;
}

/// `page_info::MerchantTrustInteraction`. Entry 5 was deprecated and is not in
/// the enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MerchantTrustInteraction {
    PageInfoRowShown = 0,
    BubbleOpenedFromPageInfo = 1,
    SidePanelOpened = 2,
    BubbleClosed = 3,
    SidePanelClosed = 4,
    SidePanelOpenedOnSameTabNavigation = 6,
    SidePanelClosedOnSameTabNavigation = 7,
}

impl MerchantTrustInteraction {
    /// `kMaxValue`: the last entry of the enum.
    pub const MAX_VALUE: MerchantTrustInteraction =
        MerchantTrustInteraction::SidePanelClosedOnSameTabNavigation;
}

/// `kMerchantFamiliarityThreshold`.
pub const MERCHANT_FAMILIARITY_THRESHOLD: f64 = 5.0;

/// The histogram of the merchant trust status.
pub const MERCHANT_TRUST_STATUS_HISTOGRAM: &str = "Security.PageInfo.MerchantTrustStatus";

/// `MerchantTrustService::Delegate`: the site engagement score of a URL.
pub trait MerchantTrustDelegate {
    fn get_site_engagement_score(&self, url: &GURL) -> f64;
}

/// Whether the user may fetch from the remote optimization guide. The
/// production implementation calls
/// `optimization_guide::IsUserPermittedToFetchFromRemoteOptimizationGuide`
/// with the preferences, command line, API key cache and consent of the
/// profile. The service calls it with the off-the-record state of the profile.
pub trait OptimizationGuidePermission {
    fn is_user_permitted_to_fetch_from_remote_optimization_guide(
        &self,
        is_off_the_record: bool,
    ) -> bool;
}

/// Records a user action by name, as `base::RecordAction` does.
pub trait UserActionRecorder {
    fn record_action(&self, action: &str);
}

/// `MerchantTrustService::DecisionAndMetadata` is the pair that the optimization
/// guide returns. The service reads the metadata through
/// [`parsed_merchant_trust_signals`].
pub type DecisionAndMetadata = (OptimizationGuideDecision, Option<MerchantTrustSignalsV2>);

/// `MerchantTrustService`.
pub struct MerchantTrustService {
    delegate: Box<dyn MerchantTrustDelegate>,
    optimization_guide_decider: Option<Rc<dyn OptimizationGuideDecider>>,
    is_off_the_record: bool,
    permission: Rc<dyn OptimizationGuidePermission>,
    features: RefCell<FeatureList>,
    histograms: Histograms,
    user_actions: Rc<dyn UserActionRecorder>,
    /// Stored as in the C++ class. Nothing reads it.
    clock: RefCell<Option<Rc<dyn Clock>>>,
    weak_self: Weak<MerchantTrustService>,
    /// The test override of `IsOptimizationGuideAllowed()`. `None` asks the
    /// permission.
    optimization_guide_allowed_override: Cell<Option<bool>>,
}

impl MerchantTrustService {
    /// The constructor. Registers the merchant trust type with the decider.
    pub fn new(
        delegate: Box<dyn MerchantTrustDelegate>,
        optimization_guide_decider: Option<Rc<dyn OptimizationGuideDecider>>,
        is_off_the_record: bool,
        permission: Rc<dyn OptimizationGuidePermission>,
        histograms: Histograms,
        user_actions: Rc<dyn UserActionRecorder>,
    ) -> Rc<Self> {
        let service = Rc::new_cyclic(|weak| MerchantTrustService {
            delegate,
            optimization_guide_decider,
            is_off_the_record,
            permission,
            features: RefCell::new(FeatureList::default()),
            histograms,
            user_actions,
            clock: RefCell::new(None),
            weak_self: weak.clone(),
            optimization_guide_allowed_override: Cell::new(None),
        });
        if let Some(decider) = &service.optimization_guide_decider {
            let types: BTreeSet<OptimizationType> =
                BTreeSet::from([OptimizationType::MERCHANT_TRUST_SIGNALS_V2]);
            decider.register_optimization_types(types);
        }
        service
    }

    /// The feature overrides that the C++ code reads from the global feature
    /// list.
    pub fn feature_list(&self) -> RefMut<'_, FeatureList> {
        self.features.borrow_mut()
    }

    /// `SetClockForTesting`.
    pub fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        *self.clock.borrow_mut() = Some(clock);
    }

    /// Sets the result of the virtual `IsOptimizationGuideAllowed()` for tests.
    pub fn set_optimization_guide_allowed_for_testing(&self, allowed: bool) {
        self.optimization_guide_allowed_override.set(Some(allowed));
    }

    /// `IsOptimizationGuideAllowed()`.
    fn is_optimization_guide_allowed(&self) -> bool {
        match self.optimization_guide_allowed_override.get() {
            Some(allowed) => allowed,
            None => self
                .permission
                .is_user_permitted_to_fetch_from_remote_optimization_guide(self.is_off_the_record),
        }
    }

    /// `GetMerchantTrustInfo`: asynchronously fetches merchant trust information
    /// for the URL. The callback runs once, with `None` when there is none.
    pub fn get_merchant_trust_info(&self, url: &GURL, callback: MerchantDataCallback) {
        if !is_valid_url_for_url_keyed_hint(url) {
            callback(url, None);
            return;
        }
        if !self.is_optimization_guide_allowed() {
            callback(url, None);
            return;
        }
        let Some(decider) = self.optimization_guide_decider.clone() else {
            callback(url, None);
            return;
        };
        let weak = self.weak_self.clone();
        let url_for_response = url.clone();
        decider.can_apply_optimization(
            url,
            OptimizationType::MERCHANT_TRUST_SIGNALS_V2,
            Box::new(
                move |decision: OptimizationGuideDecision, metadata: &OptimizationMetadata| {
                    // A callback whose service is gone is dropped without running,
                    // as an invalidated weak pointer does.
                    if let Some(service) = weak.upgrade() {
                        service.on_can_apply_optimization_complete(
                            &url_for_response,
                            callback,
                            decision,
                            metadata,
                        );
                    }
                },
            ),
        );
    }

    /// `OnCanApplyOptimizationComplete`.
    fn on_can_apply_optimization_complete(
        &self,
        url: &GURL,
        callback: MerchantDataCallback,
        decision: OptimizationGuideDecision,
        metadata: &OptimizationMetadata,
    ) {
        if decision != OptimizationGuideDecision::Unknown {
            let merchant_trust_metadata = parsed_merchant_trust_signals(metadata);
            let data = self.get_merchant_data_from_proto(merchant_trust_metadata.as_ref());
            callback(url, data);
            return;
        }
        let sample_data_enabled =
            MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA.get(&self.features.borrow());
        if sample_data_enabled {
            callback(url, Some(sample_data()));
            return;
        }
        callback(url, None);
    }

    /// `GetMerchantDataFromProto`.
    fn get_merchant_data_from_proto(
        &self,
        metadata: Option<&MerchantTrustSignalsV2>,
    ) -> Option<MerchantData> {
        let status = validate_proto(metadata);
        self.histograms
            .record(MERCHANT_TRUST_STATUS_HISTOGRAM, status as i32 as i64);

        let enabled_without_summary =
            is_merchant_trust_without_summary_enabled(&self.features.borrow())
                && status == MerchantTrustStatus::ValidWithMissingReviewsSummary;
        if status != MerchantTrustStatus::Valid && !enabled_without_summary {
            return None;
        }

        // The status is not `NoResult` here, so the metadata is set.
        let proto = metadata?;
        if !proto.is_initialized() {
            return None;
        }
        let mut merchant_data = MerchantData::default();
        if let Some(star_rating) = proto.merchant_star_rating {
            merchant_data.star_rating = star_rating;
        }
        if let Some(count_rating) = proto.merchant_count_rating {
            merchant_data.count_rating = u32::try_from(count_rating).unwrap_or(0);
        }
        if let Some(page_url) = &proto.merchant_details_page_url {
            merchant_data.page_url = parse_gurl(page_url);
        }
        if let Some(summary) = &proto.shopper_voice_summary {
            merchant_data.reviews_summary = summary.clone();
        }
        Some(merchant_data)
    }

    /// `RecordMerchantTrustInteraction`.
    pub fn record_merchant_trust_interaction(
        &self,
        url: &GURL,
        interaction: MerchantTrustInteraction,
    ) {
        let familiarity =
            if self.delegate.get_site_engagement_score(url) >= MERCHANT_FAMILIARITY_THRESHOLD {
                MerchantFamiliarity::Familiar
            } else {
                MerchantFamiliarity::NotFamiliar
            };
        let histogram_name = format!(
            "Security.PageInfo.MerchantTrustInteraction.{}",
            familiarity_string(familiarity)
        );
        let user_action = format!(
            "MerchantTrust.{}.{}",
            user_action_string(interaction),
            familiarity_string(familiarity)
        );
        self.histograms
            .record(&histogram_name, interaction as i32 as i64);
        self.user_actions.record_action(&user_action);
        self.record_engagement_score(url, interaction);
    }

    /// `RecordMerchantTrustUkm`. The recorder is the one that the C++ code gets
    /// from `ukm::UkmRecorder::Get()`.
    pub fn record_merchant_trust_ukm(
        &self,
        source_id: SourceId,
        interaction: MerchantTrustInteraction,
        recorder: Option<&dyn UkmRecorder>,
    ) {
        if source_id == INVALID_SOURCE_ID {
            return;
        }
        let event_name = match interaction {
            MerchantTrustInteraction::PageInfoRowShown => "Shopping.MerchantTrust.RowSeen",
            MerchantTrustInteraction::BubbleOpenedFromPageInfo => {
                "Shopping.MerchantTrust.BubbleOpened"
            }
            MerchantTrustInteraction::SidePanelOpened => "Shopping.MerchantTrust.SidePanelOpened",
            MerchantTrustInteraction::BubbleClosed
            | MerchantTrustInteraction::SidePanelClosed
            | MerchantTrustInteraction::SidePanelOpenedOnSameTabNavigation
            | MerchantTrustInteraction::SidePanelClosedOnSameTabNavigation => return,
        };
        let mut builder = UkmEntryBuilder::new(source_id, event_name);
        builder.set_metric("HasOccurred", 1);
        builder.record(recorder);
    }

    /// `RecordEngagementScore`.
    fn record_engagement_score(&self, url: &GURL, interaction: MerchantTrustInteraction) {
        let engagement_score = self.delegate.get_site_engagement_score(url);
        let histogram_name = match interaction {
            MerchantTrustInteraction::PageInfoRowShown => {
                "Security.PageInfo.MerchantTrustEngagement.PageInfoRowShown"
            }
            MerchantTrustInteraction::BubbleOpenedFromPageInfo => {
                "Security.PageInfo.MerchantTrustEngagement.BubbleOpened"
            }
            MerchantTrustInteraction::SidePanelOpened => {
                "Security.PageInfo.MerchantTrustEngagement.SidePanelOpened"
            }
            MerchantTrustInteraction::BubbleClosed
            | MerchantTrustInteraction::SidePanelClosed
            | MerchantTrustInteraction::SidePanelOpenedOnSameTabNavigation
            | MerchantTrustInteraction::SidePanelClosedOnSameTabNavigation => return,
        };
        // UMA_HISTOGRAM_COUNTS_100 takes an int: the score is truncated.
        self.histograms
            .record(histogram_name, engagement_score as i64);
    }
}

/// `GetUserActionString`.
fn user_action_string(interaction: MerchantTrustInteraction) -> &'static str {
    match interaction {
        MerchantTrustInteraction::PageInfoRowShown => "PageInfoRowSeen",
        MerchantTrustInteraction::BubbleOpenedFromPageInfo => "BubbleOpenedFromPageInfo",
        MerchantTrustInteraction::SidePanelOpened => "SidePanelOpened",
        MerchantTrustInteraction::BubbleClosed => "BubbleClosed",
        MerchantTrustInteraction::SidePanelClosed => "SidePanelClosed",
        MerchantTrustInteraction::SidePanelOpenedOnSameTabNavigation => {
            "SidePanelOpenedOnSameTabNavigation"
        }
        MerchantTrustInteraction::SidePanelClosedOnSameTabNavigation => {
            "SidePanelClosedOnSameTabNavigation"
        }
    }
}

/// `GetFamiliarityString`.
fn familiarity_string(familiarity: MerchantFamiliarity) -> &'static str {
    match familiarity {
        MerchantFamiliarity::Familiar => "FamiliarSite",
        MerchantFamiliarity::NotFamiliar => "UnfamiliarSite",
    }
}

/// `GetSampleData()`: the data that the sample-data parameter shows.
fn sample_data() -> MerchantData {
    MerchantData {
        star_rating: 4.5,
        count_rating: 100,
        page_url: parse_gurl(
            "https://customerreviews.google.com/v/merchant?q=amazon.com&c=US&gl=US",
        ),
        reviews_summary: "This is a test summary for the merchant trust side panel.".to_owned(),
    }
}

/// `ParsedMetadata<commerce::MerchantTrustSignalsV2>()`: the message of the
/// metadata if its type is `MerchantTrustSignalsV2` and it parses. The type is
/// compared by the last part of its name, as `ParsedAnyMetadata` does.
fn parsed_merchant_trust_signals(
    metadata: &OptimizationMetadata,
) -> Option<MerchantTrustSignalsV2> {
    let any: &Any = metadata.any_metadata()?;
    let any_type_name = any
        .type_url()
        .split(['.', '/'])
        .map(chromium_base::strings::trim_ascii_whitespace)
        .rfind(|part| !part.is_empty())?;
    if any_type_name != "MerchantTrustSignalsV2" {
        return None;
    }
    MerchantTrustSignalsV2::decode(any.value()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use chromium_base::time::TestClock;
    use components_omnibox_s1::optimization_guide_decision::{
        OptimizationGuideDecisionCallback, OptimizationTypeSet,
    };
    use components_optimization_guide_s8::optimization_guide_decider::OptimizationGuideDecider;
    use components_speech_s1::page_info_features::{
        MERCHANT_TRUST, MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA_NAME,
        MERCHANT_TRUST_WITHOUT_SUMMARY_NAME,
    };

    const TEST_SUMMARY: &str = "This is a test summary.";

    fn create_valid_proto() -> MerchantTrustSignalsV2 {
        MerchantTrustSignalsV2 {
            merchant_star_rating: Some(3.8),
            merchant_count_rating: Some(45),
            merchant_details_page_url: Some("https://page_url.com".to_owned()),
            shopper_voice_summary: Some(TEST_SUMMARY.to_owned()),
            ..Default::default()
        }
    }

    /// `AnyWrapProto`: the message with the type URL of the type.
    fn any_wrap_proto(proto: &MerchantTrustSignalsV2) -> Any {
        Any {
            type_url: Some("type.googleapis.com/commerce.MerchantTrustSignalsV2".to_owned()),
            value: Some(proto.encode()),
            ..Default::default()
        }
    }

    fn build_merchant_trust_response() -> OptimizationMetadata {
        let mut meta = OptimizationMetadata::default();
        meta.set_any_metadata(any_wrap_proto(&create_valid_proto()));
        meta
    }

    /// `MockMerchantTrustServiceDelegate`: a fixed engagement score.
    struct FakeDelegate {
        score: Rc<Cell<f64>>,
    }

    impl MerchantTrustDelegate for FakeDelegate {
        fn get_site_engagement_score(&self, _url: &GURL) -> f64 {
            self.score.get()
        }
    }

    struct FakePermission {
        allowed: Cell<bool>,
    }

    impl OptimizationGuidePermission for FakePermission {
        fn is_user_permitted_to_fetch_from_remote_optimization_guide(
            &self,
            _is_off_the_record: bool,
        ) -> bool {
            self.allowed.get()
        }
    }

    #[derive(Default)]
    struct FakeUserActions {
        actions: RefCell<Vec<String>>,
    }

    impl UserActionRecorder for FakeUserActions {
        fn record_action(&self, action: &str) {
            self.actions.borrow_mut().push(action.to_owned());
        }
    }

    /// The optimization guide: answers every `CanApplyOptimization` call with
    /// the response that is set, and runs the callback at once.
    struct FakeDecider {
        response: RefCell<(OptimizationGuideDecision, OptimizationMetadata)>,
        registered: RefCell<Vec<OptimizationType>>,
    }

    impl OptimizationGuideDecider for FakeDecider {
        fn register_optimization_types(&self, optimization_types: OptimizationTypeSet) {
            self.registered.borrow_mut().extend(optimization_types);
        }

        fn can_apply_optimization(
            &self,
            _url: &GURL,
            _optimization_type: OptimizationType,
            callback: OptimizationGuideDecisionCallback,
        ) {
            let (decision, metadata) = self.response.borrow().clone();
            callback(decision, &metadata);
        }

        fn can_apply_optimization_with_metadata(
            &self,
            _url: &GURL,
            _optimization_type: OptimizationType,
            _optimization_metadata: Option<&mut OptimizationMetadata>,
        ) -> OptimizationGuideDecision {
            OptimizationGuideDecision::Unknown
        }

        fn can_apply_optimization_on_demand(
            &self,
            _urls: &[GURL],
            _optimization_types: OptimizationTypeSet,
            _request_context: chromium_proto::components::optimization_guide::proto::common_types::RequestContext,
            _callback: components_omnibox_s1::optimization_guide_decision::OnDemandOptimizationGuideDecisionRepeatingCallback,
            _request_context_metadata: Option<
                chromium_proto::components::optimization_guide::proto::hints::RequestContextMetadata,
            >,
        ) {
        }
    }

    struct Fixture {
        service: Rc<MerchantTrustService>,
        decider: Rc<FakeDecider>,
        delegate_score: Rc<Cell<f64>>,
        permission: Rc<FakePermission>,
        histograms: Histograms,
        user_actions: Rc<FakeUserActions>,
    }

    impl Fixture {
        fn new() -> Self {
            let decider = Rc::new(FakeDecider {
                response: RefCell::new((
                    OptimizationGuideDecision::Unknown,
                    build_merchant_trust_response(),
                )),
                registered: RefCell::new(Vec::new()),
            });
            let delegate_score = Rc::new(Cell::new(0.0));
            let permission = Rc::new(FakePermission {
                allowed: Cell::new(true),
            });
            let histograms = Histograms::default();
            let user_actions = Rc::new(FakeUserActions::default());
            let service = MerchantTrustService::new(
                Box::new(FakeDelegate {
                    score: Rc::clone(&delegate_score),
                }),
                Some(decider.clone()),
                false,
                permission.clone(),
                histograms.clone(),
                user_actions.clone(),
            );
            service.set_clock_for_testing(Rc::new(TestClock::default()));
            Self {
                service,
                decider,
                delegate_score,
                permission,
                histograms,
                user_actions,
            }
        }

        fn set_response(
            &self,
            decision: OptimizationGuideDecision,
            metadata: OptimizationMetadata,
        ) {
            *self.decider.response.borrow_mut() = (decision, metadata);
        }

        /// Fetches the merchant data, and checks that the callback ran once.
        fn fetch(&self) -> Option<MerchantData> {
            let result: Rc<RefCell<Option<Option<MerchantData>>>> = Rc::new(RefCell::new(None));
            let sink = Rc::clone(&result);
            self.service.get_merchant_trust_info(
                &test_url(),
                Box::new(move |_url: &GURL, info: Option<MerchantData>| {
                    assert!(sink.borrow().is_none(), "the callback ran twice");
                    *sink.borrow_mut() = Some(info);
                }),
            );
            let info = result.borrow_mut().take();
            info.expect("the callback did not run")
        }
    }

    fn test_url() -> GURL {
        parse_gurl("https://foo.com")
    }

    #[test]
    fn optimization_guide_decision_true() {
        let f = Fixture::new();
        f.set_response(
            OptimizationGuideDecision::True,
            build_merchant_trust_response(),
        );
        let info = f.fetch().expect("has a value");
        assert_eq!(info.page_url, parse_gurl("https://page_url.com"));
        assert_eq!(info.reviews_summary, TEST_SUMMARY);
    }

    #[test]
    fn optimization_guide_decision_unknown() {
        let f = Fixture::new();
        f.set_response(
            OptimizationGuideDecision::Unknown,
            build_merchant_trust_response(),
        );
        assert!(f.fetch().is_none());
    }

    #[test]
    fn no_optimization_guide_not_allowed() {
        let f = Fixture::new();
        f.permission.allowed.set(false);
        assert!(f.fetch().is_none());
    }

    #[test]
    fn sample_data() {
        let f = Fixture::new();
        {
            let mut features = f.service.feature_list();
            features.set_enabled(&MERCHANT_TRUST, true);
            features.set_param(
                &MERCHANT_TRUST,
                MERCHANT_TRUST_ENABLED_WITH_SAMPLE_DATA_NAME,
                "true",
            );
        }
        f.set_response(
            OptimizationGuideDecision::Unknown,
            build_merchant_trust_response(),
        );
        let info = f.fetch().expect("has a value");
        assert_eq!(
            info.page_url,
            parse_gurl("https://customerreviews.google.com/v/merchant?q=amazon.com&c=US&gl=US")
        );
    }

    #[test]
    fn no_result() {
        let f = Fixture::new();
        let mut metadata = OptimizationMetadata::default();
        metadata.set_any_metadata(Any::default());
        f.set_response(OptimizationGuideDecision::True, metadata);
        assert!(f.fetch().is_none());
        assert_eq!(
            f.histograms.samples(MERCHANT_TRUST_STATUS_HISTOGRAM),
            vec![MerchantTrustStatus::NoResult as i32 as i64]
        );
    }

    #[test]
    fn invalid_proto() {
        let f = Fixture::new();
        let mut proto = create_valid_proto();
        proto.merchant_details_page_url = None;
        let mut metadata = OptimizationMetadata::default();
        metadata.set_any_metadata(any_wrap_proto(&proto));
        f.set_response(OptimizationGuideDecision::True, metadata);
        assert!(f.fetch().is_none());
        assert_eq!(
            f.histograms.samples(MERCHANT_TRUST_STATUS_HISTOGRAM),
            vec![MerchantTrustStatus::MissingReviewsPageUrl as i32 as i64]
        );
    }

    #[test]
    fn valid_proto_missing_reviews_summary() {
        let f = Fixture::new();
        {
            let mut features = f.service.feature_list();
            features.set_enabled(&MERCHANT_TRUST, true);
            features.set_param(&MERCHANT_TRUST, MERCHANT_TRUST_WITHOUT_SUMMARY_NAME, "true");
        }
        let mut proto = create_valid_proto();
        proto.shopper_voice_summary = None;
        let mut metadata = OptimizationMetadata::default();
        metadata.set_any_metadata(any_wrap_proto(&proto));
        f.set_response(OptimizationGuideDecision::True, metadata);
        let info = f.fetch().expect("has a value");
        assert_eq!(info.page_url, parse_gurl("https://page_url.com"));
        assert_eq!(info.reviews_summary, "");
        assert_eq!(
            f.histograms.samples(MERCHANT_TRUST_STATUS_HISTOGRAM),
            vec![MerchantTrustStatus::ValidWithMissingReviewsSummary as i32 as i64]
        );
    }

    #[test]
    fn valid_proto_missing_reviews_summary_no_data() {
        let f = Fixture::new();
        {
            let mut features = f.service.feature_list();
            features.set_enabled(&MERCHANT_TRUST, true);
            features.set_param(
                &MERCHANT_TRUST,
                MERCHANT_TRUST_WITHOUT_SUMMARY_NAME,
                "false",
            );
        }
        let mut proto = create_valid_proto();
        proto.shopper_voice_summary = None;
        let mut metadata = OptimizationMetadata::default();
        metadata.set_any_metadata(any_wrap_proto(&proto));
        f.set_response(OptimizationGuideDecision::True, metadata);
        assert!(f.fetch().is_none());
        assert_eq!(
            f.histograms.samples(MERCHANT_TRUST_STATUS_HISTOGRAM),
            vec![MerchantTrustStatus::ValidWithMissingReviewsSummary as i32 as i64]
        );
    }

    #[test]
    fn record_merchant_trust_interaction_familiar_site() {
        let f = Fixture::new();
        f.delegate_score.set(MERCHANT_FAMILIARITY_THRESHOLD);
        f.service.record_merchant_trust_interaction(
            &test_url(),
            MerchantTrustInteraction::PageInfoRowShown,
        );
        assert_eq!(
            f.user_actions.actions.borrow().as_slice(),
            ["MerchantTrust.PageInfoRowSeen.FamiliarSite".to_owned()]
        );
        assert_eq!(
            f.histograms
                .samples("Security.PageInfo.MerchantTrustInteraction.FamiliarSite"),
            vec![MerchantTrustInteraction::PageInfoRowShown as i32 as i64]
        );
        assert_eq!(
            f.histograms.count(
                "Security.PageInfo.MerchantTrustEngagement.PageInfoRowShown",
                MERCHANT_FAMILIARITY_THRESHOLD as i64,
            ),
            1
        );
    }

    #[test]
    fn record_merchant_trust_interaction_unfamiliar_site() {
        let f = Fixture::new();
        f.delegate_score.set(MERCHANT_FAMILIARITY_THRESHOLD - 0.1);
        f.service.record_merchant_trust_interaction(
            &test_url(),
            MerchantTrustInteraction::BubbleOpenedFromPageInfo,
        );
        assert_eq!(
            f.user_actions.actions.borrow().as_slice(),
            ["MerchantTrust.BubbleOpenedFromPageInfo.UnfamiliarSite".to_owned()]
        );
        assert_eq!(
            f.histograms
                .samples("Security.PageInfo.MerchantTrustInteraction.UnfamiliarSite"),
            vec![MerchantTrustInteraction::BubbleOpenedFromPageInfo as i32 as i64]
        );
        assert_eq!(
            f.histograms.count(
                "Security.PageInfo.MerchantTrustEngagement.BubbleOpened",
                (MERCHANT_FAMILIARITY_THRESHOLD - 1.0) as i64,
            ),
            1
        );
    }
}
