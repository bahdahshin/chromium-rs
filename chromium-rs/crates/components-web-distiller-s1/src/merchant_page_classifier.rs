// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/merchant_page_classifier.h` and `.cc`: classifies a
//! merchant page as a checkout page or an order confirmation page from its URL
//! and title, and tracks the result for the current navigation of a tab.
//!
//! Differences from the C++:
//!
//! - RE2 is a third-party library. The regular expressions are compiled through
//!   the [`RegexCompiler`] trait, which the caller supplies.
//! - `base::FeatureList` is not a global here. The feature list is passed to the
//!   calls that read a feature or a parameter.
//! - `base::SupportsUserData` is the trait [`SupportsUserData`] of this module.
//!   The classifier is cached under the same key, and the cache is per user
//!   data object, as in C++.
//! - `UTF16ToUTF8` replaces an unpaired surrogate with U+FFFD, and so does
//!   `String::from_utf16_lossy`. The URL spec is ASCII, so it is matched as
//!   text. A spec that is not valid UTF-8 is never matched.
//! - The UMA and UKM recording of the classification is not
//!   ported, as the C++ does not record them yet.

use std::any::Any;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_payments_s1::features::{
    CHECKOUT_TELEMETRY, CHECKOUT_TELEMETRY_CHECKOUT_TITLE_REGEX,
    CHECKOUT_TELEMETRY_CHECKOUT_URL_REGEX, CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_TITLE_REGEX,
    CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_URL_REGEX,
};
use url_s2::gurl::GURL;

/// The compiled form of a regular expression (`re2::RE2`).
pub trait Regex {
    /// `RE2::PartialMatch(text, regex)`: whether the pattern matches anywhere
    /// in `text`.
    fn partial_match(&self, text: &str) -> bool;
}

/// Compiles the patterns of the classifier (`re2::RE2` with the options of the
/// C++: case insensitive unless `case_sensitive`, and no error log).
pub trait RegexCompiler {
    /// Returns `None` if the pattern is not valid, as `RE2::ok()` is false.
    fn compile(&self, pattern: &str, case_sensitive: bool) -> Option<Box<dyn Regex>>;
}

/// `base::SupportsUserData`: an object that holds data by key.
pub trait SupportsUserData {
    /// `GetUserData(key)`.
    fn get_user_data(&self, key: &str) -> Option<Rc<dyn Any>>;
    /// `SetUserData(key, data)`.
    fn set_user_data(&self, key: &str, data: Rc<dyn Any>);
}

/// `payments::MerchantPageType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MerchantPageType {
    #[default]
    None = 0,
    CheckoutPage = 1,
    OrderConfirmationPage = 2,
}

/// `payments::WebPaymentsClassifierResult`. The values are logged, so they
/// are not renumbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WebPaymentsClassifierResult {
    #[default]
    NoMatch = 0,
    UrlOnly = 1,
    TitleOnly = 2,
    BothUrlAndTitle = 3,
}

impl WebPaymentsClassifierResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BothUrlAndTitle;
}

/// `payments::MerchantClassificationResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MerchantClassificationResult {
    pub page_type: MerchantPageType,
    pub match_source: WebPaymentsClassifierResult,
}

/// `payments::MerchantPageClassifier`: the four compiled regular expressions.
pub struct MerchantPageClassifier {
    order_confirmation_url_regex: Option<Box<dyn Regex>>,
    order_confirmation_title_regex: Option<Box<dyn Regex>>,
    checkout_url_regex: Option<Box<dyn Regex>>,
    checkout_title_regex: Option<Box<dyn Regex>>,
}

/// `CompileParamRegex`: an empty pattern, or one that does not compile, gives
/// no regular expression.
fn compile_param_regex(compiler: &dyn RegexCompiler, pattern: &str) -> Option<Box<dyn Regex>> {
    if pattern.is_empty() {
        return None;
    }
    compiler.compile(pattern, false)
}

/// `Matches`: an empty text never matches.
fn matches(regex: Option<&dyn Regex>, text: &str) -> bool {
    match regex {
        Some(regex) => !text.is_empty() && regex.partial_match(text),
        None => false,
    }
}

/// `ToWebPaymentsClassifierResult`.
fn to_web_payments_classifier_result(
    url_matched: bool,
    title_matched: bool,
) -> WebPaymentsClassifierResult {
    match (url_matched, title_matched) {
        (true, true) => WebPaymentsClassifierResult::BothUrlAndTitle,
        (true, false) => WebPaymentsClassifierResult::UrlOnly,
        (false, true) => WebPaymentsClassifierResult::TitleOnly,
        (false, false) => WebPaymentsClassifierResult::NoMatch,
    }
}

impl MerchantPageClassifier {
    /// `MerchantPageClassifier()`: reads the four feature parameters.
    pub fn new(compiler: &dyn RegexCompiler, features: &FeatureList) -> Self {
        Self {
            order_confirmation_url_regex: compile_param_regex(
                compiler,
                &CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_URL_REGEX.get_string(features),
            ),
            order_confirmation_title_regex: compile_param_regex(
                compiler,
                &CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_TITLE_REGEX.get_string(features),
            ),
            checkout_url_regex: compile_param_regex(
                compiler,
                &CHECKOUT_TELEMETRY_CHECKOUT_URL_REGEX.get_string(features),
            ),
            checkout_title_regex: compile_param_regex(
                compiler,
                &CHECKOUT_TELEMETRY_CHECKOUT_TITLE_REGEX.get_string(features),
            ),
        }
    }

    /// `Classify(url, page_title)`. Only HTTP and HTTPS pages are classified.
    /// Order confirmation rules run before checkout rules.
    pub fn classify(&self, url: &GURL, page_title: &[u16]) -> MerchantClassificationResult {
        if !url.is_valid() || !url.scheme_is_http_or_https() {
            return MerchantClassificationResult::default();
        }
        let spec = std::str::from_utf8(url.spec()).unwrap_or("");
        let title = String::from_utf16_lossy(page_title);

        let order_confirmation_source = to_web_payments_classifier_result(
            matches(self.order_confirmation_url_regex.as_deref(), spec),
            matches(self.order_confirmation_title_regex.as_deref(), &title),
        );
        if order_confirmation_source != WebPaymentsClassifierResult::NoMatch {
            return MerchantClassificationResult {
                page_type: MerchantPageType::OrderConfirmationPage,
                match_source: order_confirmation_source,
            };
        }

        let checkout_source = to_web_payments_classifier_result(
            matches(self.checkout_url_regex.as_deref(), spec),
            matches(self.checkout_title_regex.as_deref(), &title),
        );
        if checkout_source != WebPaymentsClassifierResult::NoMatch {
            return MerchantClassificationResult {
                page_type: MerchantPageType::CheckoutPage,
                match_source: checkout_source,
            };
        }

        MerchantClassificationResult::default()
    }
}

/// `kMerchantPageClassifierUserDataKey`.
const MERCHANT_PAGE_CLASSIFIER_USER_DATA_KEY: &str = "payments_merchant_page_classifier";

/// `GetOrCreateClassifier`: the classifier cached on `user_data`, created on
/// first access. Tabs that share the user data reuse the compiled regexes.
/// Only called once `CHECKOUT_TELEMETRY` is enabled, since creating a
/// classifier reads the feature parameters.
fn get_or_create_classifier(
    user_data: &dyn SupportsUserData,
    compiler: &dyn RegexCompiler,
    features: &FeatureList,
) -> Rc<MerchantPageClassifier> {
    if let Some(data) = user_data.get_user_data(MERCHANT_PAGE_CLASSIFIER_USER_DATA_KEY) {
        if let Ok(classifier) = data.downcast::<MerchantPageClassifier>() {
            return classifier;
        }
    }
    let classifier = Rc::new(MerchantPageClassifier::new(compiler, features));
    user_data.set_user_data(
        MERCHANT_PAGE_CLASSIFIER_USER_DATA_KEY,
        classifier.clone() as Rc<dyn Any>,
    );
    classifier
}

/// `MerchantNavigationInfo`: facts copied from a committed primary main-frame
/// navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MerchantNavigationInfo {
    pub is_http_or_https: bool,
    pub is_history: bool,
    pub is_reload: bool,
    pub is_error_page: bool,
    pub http_status_code: i32,
    pub is_origin_opaque: bool,
}

/// `IsEligibleNavigation`.
fn is_eligible_navigation(info: &MerchantNavigationInfo) -> bool {
    // Skip non-classifiable navigations: non-HTTP(S) URLs, history/reloads,
    // error pages, HTTP 4xx/5xx responses, and opaque origins.
    let is_http_error = (400..=599).contains(&info.http_status_code);
    info.is_http_or_https
        && !info.is_history
        && !info.is_reload
        && !info.is_error_page
        && !is_http_error
        && !info.is_origin_opaque
}

/// `MerchantPageNavigationTracker`: the classification state of the current
/// navigation of a tab.
pub struct MerchantPageNavigationTracker<'a> {
    user_data: &'a dyn SupportsUserData,
    state: State,
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    eligible: bool,
    classified_checkout: bool,
    classified_order_confirmation: bool,
}

impl<'a> MerchantPageNavigationTracker<'a> {
    /// `MerchantPageNavigationTracker(user_data)`. The user data must outlive
    /// the tracker.
    pub fn new(user_data: &'a dyn SupportsUserData) -> Self {
        Self {
            user_data,
            state: State::default(),
        }
    }

    /// `OnNavigationCommitted`: resets tracking. Tracking starts only when the
    /// navigation is eligible and `CHECKOUT_TELEMETRY` is enabled.
    pub fn on_navigation_committed(
        &mut self,
        features: &FeatureList,
        info: &MerchantNavigationInfo,
    ) {
        let eligible = is_eligible_navigation(info) && features.is_enabled(&CHECKOUT_TELEMETRY);
        self.state = State {
            eligible,
            classified_checkout: false,
            classified_order_confirmation: false,
        };
    }

    /// `OnTitleUpdated`: classifies `url` and `page_title` for the active
    /// navigation when it is eligible.
    pub fn on_title_updated(
        &mut self,
        compiler: &dyn RegexCompiler,
        features: &FeatureList,
        url: &GURL,
        page_title: &[u16],
    ) {
        if !self.state.eligible
            || (self.state.classified_checkout && self.state.classified_order_confirmation)
        {
            return;
        }
        let classifier = get_or_create_classifier(self.user_data, compiler, features);
        let result = classifier.classify(url, page_title);
        if result.page_type == MerchantPageType::CheckoutPage {
            self.state.classified_checkout = true;
        } else if result.page_type == MerchantPageType::OrderConfirmationPage {
            self.state.classified_order_confirmation = true;
        }
    }

    /// `classified_checkout_for_testing()`.
    pub fn classified_checkout_for_testing(&self) -> bool {
        self.state.classified_checkout
    }

    /// `classified_order_confirmation_for_testing()`.
    pub fn classified_order_confirmation_for_testing(&self) -> bool {
        self.state.classified_order_confirmation
    }
}

#[cfg(test)]
mod tests;
