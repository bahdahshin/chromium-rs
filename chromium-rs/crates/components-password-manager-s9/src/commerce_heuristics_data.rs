// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/commerce_heuristics_data.{h,cc}`.
//!
//! The data comes from JSON that the component installer passes in. The
//! patterns are kept as [`Re2`] values: the pattern text and the case option,
//! which is what this file sets and reads. Matching is done by the callers.
//!
//! The C++ singleton `GetInstance()` is a thread-local value here, reached
//! through [`CommerceHeuristicsData::get_instance`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{time_delta_from_string, TimeDelta};
use chromium_base::value::{Dict, JsonOptions, Value};
use components_update_client_s1::version::Version;

// CommerceHintHeuristics types.
const MERCHANT_NAME_TYPE: &str = "merchant_name";
const MERCHANT_CART_URL_TYPE: &str = "cart_url";
const MERCHANT_CART_URL_REGEX_TYPE: &str = "cart_url_regex";
const MERCHANT_CHECKOUT_URL_REGEX_TYPE: &str = "checkout_url_regex";
const MERCHANT_PURCHASE_URL_REGEX_TYPE: &str = "purchase_url_regex";
const SKIP_ADD_TO_CART_REGEX_TYPE: &str = "skip_add_to_cart_regex";

// CommerceGlobalHeuristics types.
const SKIP_PRODUCT_PATTERN_TYPE: &str = "sensitive_product_regex";
const RULE_DISCOUNT_PARTNER_MERCHANT_PATTERN_TYPE: &str = "rule_discount_partner_merchant_regex";
const COUPON_DISCOUNT_PARTNER_MERCHANT_PATTERN_TYPE: &str =
    "coupon_discount_partner_merchant_regex";
const NO_DISCOUNT_MERCHANT_PATTERN_TYPE: &str = "no_discount_merchant_regex";
const CART_PAGE_URL_PATTERN_TYPE: &str = "cart_page_url_regex";
const CHECKOUT_PAGE_URL_PATTERN_TYPE: &str = "checkout_page_url_regex";
const PURCHASE_BUTTON_TEXT_PATTERN_TYPE: &str = "purchase_button_text_regex";
const ADD_TO_CART_REQUEST_PATTERN_TYPE: &str = "add_to_cart_request_regex";
const DISCOUNT_FETCH_DELAY_TYPE: &str = "discount_fetch_delay";

/// The part of `re2::RE2` that this file uses: the pattern text, and whether
/// the match is case sensitive. The C++ constructor does not check that the
/// pattern compiles, so none is checked here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Re2 {
    pattern: String,
    case_sensitive: bool,
}

impl Re2 {
    /// `re2::RE2(pattern, options)` with `set_case_sensitive(case_sensitive)`.
    pub fn new(pattern: String, case_sensitive: bool) -> Self {
        Self {
            pattern,
            case_sensitive,
        }
    }

    /// `RE2::pattern()`.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Whether the options make the match case sensitive.
    pub fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }
}

/// `commerce_heuristics::CommerceHeuristicsData`.
pub struct CommerceHeuristicsData {
    version: Version,
    hint_heuristics: Dict,
    global_heuristics: Dict,
    global_heuristics_string: String,
    product_skip_pattern: Option<Rc<Re2>>,
    rule_discount_partner_merchant_pattern: Option<Rc<Re2>>,
    coupon_discount_partner_merchant_pattern: Option<Rc<Re2>>,
    no_discount_merchant_pattern: Option<Rc<Re2>>,
    cart_url_pattern: Option<Rc<Re2>>,
    checkout_url_pattern: Option<Rc<Re2>>,
    purchase_button_pattern: Option<Rc<Re2>>,
    add_to_cart_request_pattern: Option<Rc<Re2>>,
    domain_cart_url_pattern_mapping: BTreeMap<String, Rc<Re2>>,
    domain_checkout_url_pattern_mapping: BTreeMap<String, Rc<Re2>>,
    domain_purchase_url_pattern_mapping: BTreeMap<String, Rc<Re2>>,
    domain_skip_add_to_cart_pattern_mapping: BTreeMap<String, Rc<Re2>>,
    product_id_json: String,
    cart_extraction_script: String,
}

thread_local! {
    static INSTANCE: RefCell<CommerceHeuristicsData> =
        RefCell::new(CommerceHeuristicsData::new());
}

impl CommerceHeuristicsData {
    /// `CommerceHeuristicsData()`: no version and no data.
    pub fn new() -> Self {
        Self {
            // An empty version is invalid, as the default `base::Version` is.
            version: Version::parse(""),
            hint_heuristics: Dict::new(),
            global_heuristics: Dict::new(),
            global_heuristics_string: String::new(),
            product_skip_pattern: None,
            rule_discount_partner_merchant_pattern: None,
            coupon_discount_partner_merchant_pattern: None,
            no_discount_merchant_pattern: None,
            cart_url_pattern: None,
            checkout_url_pattern: None,
            purchase_button_pattern: None,
            add_to_cart_request_pattern: None,
            domain_cart_url_pattern_mapping: BTreeMap::new(),
            domain_checkout_url_pattern_mapping: BTreeMap::new(),
            domain_purchase_url_pattern_mapping: BTreeMap::new(),
            domain_skip_add_to_cart_pattern_mapping: BTreeMap::new(),
            product_id_json: String::new(),
            cart_extraction_script: String::new(),
        }
    }

    /// `GetInstance()`: the instance of the current thread, passed to `f`.
    ///
    /// `f` must not call `get_instance` again, as the instance is borrowed.
    pub fn get_instance<T>(f: impl FnOnce(&mut CommerceHeuristicsData) -> T) -> T {
        INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
    }

    /// `UpdateVersion(version)`: called by the component installer.
    pub fn update_version(&mut self, version: Version) {
        self.version = version;
    }

    /// `GetVersion()`: the version text, or the empty string when the version
    /// is not valid.
    pub fn get_version(&self) -> String {
        if !self.version.is_valid() {
            return String::new();
        }
        self.version.get_string()
    }

    /// `PopulateDataFromComponent`: parses and caches the heuristics.
    ///
    /// Returns false, and keeps the old data, when either of the two JSON texts
    /// is not a dictionary.
    pub fn populate_data_from_component(
        &mut self,
        hint_json_data: &str,
        global_json_data: &str,
        product_id_json_data: &str,
        cart_extraction_script: &str,
    ) -> bool {
        let Some(Value::Dict(hint_json_value)) =
            Value::from_json_with(hint_json_data, JsonOptions::CHROMIUM_EXTENSIONS)
        else {
            return false;
        };
        let Some(Value::Dict(global_json_value)) =
            Value::from_json_with(global_json_data, JsonOptions::CHROMIUM_EXTENSIONS)
        else {
            return false;
        };

        self.hint_heuristics = hint_json_value;
        self.global_heuristics_string = global_json_data.to_owned();
        self.global_heuristics = global_json_value;

        // Global regex patterns.
        self.product_skip_pattern = self.construct_global_regex(SKIP_PRODUCT_PATTERN_TYPE);
        self.rule_discount_partner_merchant_pattern =
            self.construct_global_regex(RULE_DISCOUNT_PARTNER_MERCHANT_PATTERN_TYPE);
        self.coupon_discount_partner_merchant_pattern =
            self.construct_global_regex(COUPON_DISCOUNT_PARTNER_MERCHANT_PATTERN_TYPE);
        self.no_discount_merchant_pattern =
            self.construct_global_regex(NO_DISCOUNT_MERCHANT_PATTERN_TYPE);
        self.cart_url_pattern = self.construct_global_regex(CART_PAGE_URL_PATTERN_TYPE);
        self.checkout_url_pattern = self.construct_global_regex(CHECKOUT_PAGE_URL_PATTERN_TYPE);
        self.purchase_button_pattern =
            self.construct_global_regex(PURCHASE_BUTTON_TEXT_PATTERN_TYPE);
        self.add_to_cart_request_pattern =
            self.construct_global_regex(ADD_TO_CART_REQUEST_PATTERN_TYPE);

        self.product_id_json = product_id_json_data.to_owned();
        self.cart_extraction_script = cart_extraction_script.to_owned();

        self.domain_cart_url_pattern_mapping.clear();
        self.domain_checkout_url_pattern_mapping.clear();
        self.domain_purchase_url_pattern_mapping.clear();
        self.domain_skip_add_to_cart_pattern_mapping.clear();
        true
    }

    /// `GetMerchantName(domain)`.
    pub fn get_merchant_name(&self, domain: &str) -> Option<String> {
        self.get_commerce_hint_heuristics(MERCHANT_NAME_TYPE, domain)
    }

    /// `GetMerchantCartURL(domain)`.
    pub fn get_merchant_cart_url(&self, domain: &str) -> Option<String> {
        self.get_commerce_hint_heuristics(MERCHANT_CART_URL_TYPE, domain)
    }

    /// `GetHintHeuristicsJSONForDomain(domain)`: the heuristics of `domain` as
    /// compact JSON, inside an object with the domain as its only key. Nothing
    /// when the domain has no heuristics, or none that are non-empty.
    pub fn get_hint_heuristics_json_for_domain(&self, domain: &str) -> Option<String> {
        let Some(Value::Dict(domain_heuristics)) = self.hint_heuristics.get(domain) else {
            return None;
        };
        if domain_heuristics.is_empty() {
            return None;
        }
        let mut res_dic = Dict::new();
        res_dic.insert(domain.to_owned(), Value::Dict(domain_heuristics.clone()));
        Some(Value::Dict(res_dic).to_json())
    }

    /// `GetGlobalHeuristicsJSON()`: the global JSON text as it was given.
    pub fn get_global_heuristics_json(&self) -> Option<String> {
        Some(self.global_heuristics_string.clone())
    }

    /// `GetProductSkipPattern()`.
    pub fn get_product_skip_pattern(&self) -> Option<Rc<Re2>> {
        self.product_skip_pattern.clone()
    }

    /// `GetRuleDiscountPartnerMerchantPattern()`.
    pub fn get_rule_discount_partner_merchant_pattern(&self) -> Option<Rc<Re2>> {
        self.rule_discount_partner_merchant_pattern.clone()
    }

    /// `GetCouponDiscountPartnerMerchantPattern()`.
    pub fn get_coupon_discount_partner_merchant_pattern(&self) -> Option<Rc<Re2>> {
        self.coupon_discount_partner_merchant_pattern.clone()
    }

    /// `GetNoDiscountMerchantPattern()`.
    pub fn get_no_discount_merchant_pattern(&self) -> Option<Rc<Re2>> {
        self.no_discount_merchant_pattern.clone()
    }

    /// `GetCartPageURLPattern()`.
    pub fn get_cart_page_url_pattern(&self) -> Option<Rc<Re2>> {
        self.cart_url_pattern.clone()
    }

    /// `GetCheckoutPageURLPattern()`.
    pub fn get_checkout_page_url_pattern(&self) -> Option<Rc<Re2>> {
        self.checkout_url_pattern.clone()
    }

    /// `GetPurchaseButtonTextPattern()`.
    pub fn get_purchase_button_text_pattern(&self) -> Option<Rc<Re2>> {
        self.purchase_button_pattern.clone()
    }

    /// `GetAddToCartRequestPattern()`.
    pub fn get_add_to_cart_request_pattern(&self) -> Option<Rc<Re2>> {
        self.add_to_cart_request_pattern.clone()
    }

    /// `GetCartPageURLPatternForDomain(domain)`. The pattern is compiled on the
    /// first request and kept until the data is populated again.
    pub fn get_cart_page_url_pattern_for_domain(&mut self, domain: &str) -> Option<Rc<Re2>> {
        commerce_hint_heuristics_regex(
            &self.hint_heuristics,
            &mut self.domain_cart_url_pattern_mapping,
            MERCHANT_CART_URL_REGEX_TYPE,
            domain,
        )
    }

    /// `GetCheckoutPageURLPatternForDomain(domain)`.
    pub fn get_checkout_page_url_pattern_for_domain(&mut self, domain: &str) -> Option<Rc<Re2>> {
        commerce_hint_heuristics_regex(
            &self.hint_heuristics,
            &mut self.domain_checkout_url_pattern_mapping,
            MERCHANT_CHECKOUT_URL_REGEX_TYPE,
            domain,
        )
    }

    /// `GetPurchasePageURLPatternForDomain(domain)`.
    pub fn get_purchase_page_url_pattern_for_domain(&mut self, domain: &str) -> Option<Rc<Re2>> {
        commerce_hint_heuristics_regex(
            &self.hint_heuristics,
            &mut self.domain_purchase_url_pattern_mapping,
            MERCHANT_PURCHASE_URL_REGEX_TYPE,
            domain,
        )
    }

    /// `GetSkipAddToCartPatternForDomain(domain)`: the pattern of the XHR request
    /// URLs that are ignored for AddToCart detection.
    pub fn get_skip_add_to_cart_pattern_for_domain(&mut self, domain: &str) -> Option<Rc<Re2>> {
        commerce_hint_heuristics_regex(
            &self.hint_heuristics,
            &mut self.domain_skip_add_to_cart_pattern_mapping,
            SKIP_ADD_TO_CART_REGEX_TYPE,
            domain,
        )
    }

    /// `GetProductIDExtractionJSON()`.
    pub fn get_product_id_extraction_json(&self) -> String {
        self.product_id_json.clone()
    }

    /// `GetCartProductExtractionScript()`.
    pub fn get_cart_product_extraction_script(&self) -> String {
        self.cart_extraction_script.clone()
    }

    /// `GetDiscountFetchDelay()`: the delay from the global heuristics, parsed
    /// with `base::TimeDeltaFromString`.
    pub fn get_discount_fetch_delay(&self) -> Option<TimeDelta> {
        let delay_value = self.get_commerce_global_heuristics(DISCOUNT_FETCH_DELAY_TYPE)?;
        time_delta_from_string(&delay_value)
    }

    /// `GetCommerceHintHeuristics(type, domain)`: the text of `type` for `domain`.
    fn get_commerce_hint_heuristics(&self, type_: &str, domain: &str) -> Option<String> {
        commerce_hint_heuristics(&self.hint_heuristics, type_, domain)
    }

    /// `GetCommerceGlobalHeuristics(type)`: the text of `type` in the global data.
    fn get_commerce_global_heuristics(&self, type_: &str) -> Option<String> {
        self.global_heuristics
            .get(type_)
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    /// `ConstructGlobalRegex(type)`: a case insensitive pattern, or nothing when
    /// the global data has no such text.
    fn construct_global_regex(&self, type_: &str) -> Option<Rc<Re2>> {
        let pattern = self.get_commerce_global_heuristics(type_)?;
        Some(Rc::new(Re2::new(pattern, false)))
    }
}

impl Default for CommerceHeuristicsData {
    fn default() -> Self {
        Self::new()
    }
}

/// `GetCommerceHintHeuristics(type, domain)` on the hint data: nothing when the
/// domain is absent, or when `type` is absent or not a string.
fn commerce_hint_heuristics(hint: &Dict, type_: &str, domain: &str) -> Option<String> {
    let Some(Value::Dict(domain_heuristics)) = hint.get(domain) else {
        return None;
    };
    domain_heuristics
        .get(type_)
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// `GetCommerceHintHeuristicsRegex`: the compiled pattern of `type` for `domain`,
/// compiled once and cached in `map`. Nothing when the pattern is absent; a
/// missing pattern is not cached.
fn commerce_hint_heuristics_regex(
    hint: &Dict,
    map: &mut BTreeMap<String, Rc<Re2>>,
    type_: &str,
    domain: &str,
) -> Option<Rc<Re2>> {
    if let Some(cached) = map.get(domain) {
        return Some(Rc::clone(cached));
    }
    let pattern = commerce_hint_heuristics(hint, type_, domain)?;
    let compiled = Rc::new(Re2::new(pattern, false));
    map.insert(domain.to_owned(), Rc::clone(&compiled));
    Some(compiled)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HINT_HEURISTICS_JSON_DATA: &str = r#"
      {
          "foo.com": {
              "merchant_name": "Foo",
              "cart_url": "foo.com/cart",
              "cart_url_regex" : "foo.com/([^/]+/)?cart"
          },
          "bar.com": {
              "merchant_name": "Bar",
              "checkout_url_regex" : "bar.com/([^/]+/)?checkout"
          },
          "baz.com": {
              "purchase_url_regex" : "baz.com/([^/]+/)?purchase",
              "skip_add_to_cart_regex": "dummy-request-url"
          }
      }
  "#;

    const GLOBAL_HEURISTICS_JSON_DATA: &str = r#"
      {
        "sensitive_product_regex": "\\b\\B",
        "rule_discount_partner_merchant_regex": "foo",
        "coupon_discount_partner_merchant_regex": "bar",
        "no_discount_merchant_regex": "baz",
        "cart_page_url_regex": "cart",
        "checkout_page_url_regex": "checkout",
        "purchase_button_text_regex": "purchase",
        "add_to_cart_request_regex": "add_to_cart",
        "discount_fetch_delay": "10h"
      }
  "#;

    /// A data object populated with the shared test data.
    fn populated() -> CommerceHeuristicsData {
        let mut data = CommerceHeuristicsData::new();
        assert!(data.populate_data_from_component(
            HINT_HEURISTICS_JSON_DATA,
            GLOBAL_HEURISTICS_JSON_DATA,
            "",
            ""
        ));
        data
    }

    #[test]
    fn test_version() {
        let mut data = CommerceHeuristicsData::new();
        data.update_version(Version::parse("2022.1.1.1200"));
        assert_eq!(data.get_version(), "2022.1.1.1200");

        data.update_version(Version::parse("2022.2.1.1300"));
        assert_eq!(data.get_version(), "2022.2.1.1300");
    }

    #[test]
    fn test_version_of_the_singleton() {
        CommerceHeuristicsData::get_instance(|data| {
            data.update_version(Version::parse("2022.1.1.1200"));
            assert_eq!(data.get_version(), "2022.1.1.1200");
        });
    }

    #[test]
    fn test_populate_hint_heuristics_success() {
        let mut data = CommerceHeuristicsData::new();
        assert!(data.populate_data_from_component(
            HINT_HEURISTICS_JSON_DATA,
            GLOBAL_HEURISTICS_JSON_DATA,
            "",
            ""
        ));
        let hint_heuristics = &data.hint_heuristics;
        assert_eq!(hint_heuristics.len(), 3);
        assert!(hint_heuristics.contains_key("foo.com"));
        assert!(hint_heuristics.contains_key("bar.com"));
        assert!(hint_heuristics.contains_key("baz.com"));
        let foo = hint_heuristics.get("foo.com").and_then(Value::as_dict);
        let foo = foo.expect("foo.com is a dictionary");
        assert_eq!(
            foo.get("merchant_name").and_then(Value::as_str),
            Some("Foo")
        );
        assert_eq!(
            foo.get("cart_url").and_then(Value::as_str),
            Some("foo.com/cart")
        );
        assert_eq!(
            foo.get("cart_url_regex").and_then(Value::as_str),
            Some("foo.com/([^/]+/)?cart")
        );
        let bar = hint_heuristics
            .get("bar.com")
            .and_then(Value::as_dict)
            .expect("bar.com is a dictionary");
        assert_eq!(
            bar.get("merchant_name").and_then(Value::as_str),
            Some("Bar")
        );
        assert_eq!(
            bar.get("checkout_url_regex").and_then(Value::as_str),
            Some("bar.com/([^/]+/)?checkout")
        );
        let baz = hint_heuristics
            .get("baz.com")
            .and_then(Value::as_dict)
            .expect("baz.com is a dictionary");
        assert_eq!(
            baz.get("purchase_url_regex").and_then(Value::as_str),
            Some("baz.com/([^/]+/)?purchase")
        );
        assert_eq!(
            baz.get("skip_add_to_cart_regex").and_then(Value::as_str),
            Some("dummy-request-url")
        );

        let global_heuristics = &data.global_heuristics;
        assert_eq!(global_heuristics.len(), 9);
        let global_str = |key: &str| global_heuristics.get(key).and_then(Value::as_str);
        assert_eq!(global_str("sensitive_product_regex"), Some(r"\b\B"));
        assert_eq!(
            global_str("rule_discount_partner_merchant_regex"),
            Some("foo")
        );
        assert_eq!(
            global_str("coupon_discount_partner_merchant_regex"),
            Some("bar")
        );
        assert_eq!(global_str("no_discount_merchant_regex"), Some("baz"));
        assert_eq!(global_str("cart_page_url_regex"), Some("cart"));
        assert_eq!(global_str("checkout_page_url_regex"), Some("checkout"));
        assert_eq!(global_str("purchase_button_text_regex"), Some("purchase"));
        assert_eq!(global_str("add_to_cart_request_regex"), Some("add_to_cart"));
        assert_eq!(global_str("discount_fetch_delay"), Some("10h"));
    }

    #[test]
    fn test_populate_heuristics_failure() {
        let mut data = CommerceHeuristicsData::new();
        let broken_hint_json_string = r#"
      {
          "foo.com": {
              "merchant_name": "Foo"
          },
          "bar.com": {
              "merchant_name": "Bar"
  "#;
        assert!(!data.populate_data_from_component(
            broken_hint_json_string,
            GLOBAL_HEURISTICS_JSON_DATA,
            "",
            ""
        ));
        assert!(!data.populate_data_from_component(HINT_HEURISTICS_JSON_DATA, "{", "", ""));
    }

    #[test]
    fn test_get_merchant_name() {
        let data = populated();
        assert_eq!(data.get_merchant_name("foo.com").as_deref(), Some("Foo"));
        assert_eq!(data.get_merchant_name("bar.com").as_deref(), Some("Bar"));
        assert!(data.get_merchant_name("baz.com").is_none());
        assert!(data.get_merchant_name("xyz.com").is_none());
    }

    #[test]
    fn test_get_merchant_cart_url() {
        let data = populated();
        assert_eq!(
            data.get_merchant_cart_url("foo.com").as_deref(),
            Some("foo.com/cart")
        );
        assert!(data.get_merchant_cart_url("baz.com").is_none());
    }

    #[test]
    fn test_get_product_skip_pattern() {
        let data = populated();
        assert_eq!(
            data.get_product_skip_pattern().expect("present").pattern(),
            r"\b\B"
        );
    }

    #[test]
    fn test_get_rule_discount_partner_merchant_pattern() {
        let data = populated();
        assert_eq!(
            data.get_rule_discount_partner_merchant_pattern()
                .expect("present")
                .pattern(),
            "foo"
        );
    }

    #[test]
    fn test_get_coupon_discount_partner_merchant_pattern() {
        let data = populated();
        assert_eq!(
            data.get_coupon_discount_partner_merchant_pattern()
                .expect("present")
                .pattern(),
            "bar"
        );
    }

    #[test]
    fn test_get_no_discount_merchant_pattern() {
        let data = populated();
        assert_eq!(
            data.get_no_discount_merchant_pattern()
                .expect("present")
                .pattern(),
            "baz"
        );
    }

    #[test]
    fn test_get_cart_page_url_pattern() {
        let data = populated();
        assert_eq!(
            data.get_cart_page_url_pattern().expect("present").pattern(),
            "cart"
        );
    }

    #[test]
    fn test_get_checkout_page_url_pattern() {
        let data = populated();
        assert_eq!(
            data.get_checkout_page_url_pattern()
                .expect("present")
                .pattern(),
            "checkout"
        );
    }

    #[test]
    fn test_get_purchase_button_text_pattern() {
        let data = populated();
        assert_eq!(
            data.get_purchase_button_text_pattern()
                .expect("present")
                .pattern(),
            "purchase"
        );
    }

    #[test]
    fn test_get_add_to_cart_request_pattern() {
        let data = populated();
        assert_eq!(
            data.get_add_to_cart_request_pattern()
                .expect("present")
                .pattern(),
            "add_to_cart"
        );
    }

    #[test]
    fn test_get_cart_page_url_pattern_for_domain() {
        let mut data = populated();
        assert_eq!(
            data.get_cart_page_url_pattern_for_domain("foo.com")
                .expect("present")
                .pattern(),
            "foo.com/([^/]+/)?cart"
        );
    }

    #[test]
    fn test_get_checkout_page_url_pattern_for_domain() {
        let mut data = populated();
        assert_eq!(
            data.get_checkout_page_url_pattern_for_domain("bar.com")
                .expect("present")
                .pattern(),
            "bar.com/([^/]+/)?checkout"
        );
    }

    #[test]
    fn test_get_purchase_page_url_pattern_for_domain() {
        let mut data = populated();
        assert_eq!(
            data.get_purchase_page_url_pattern_for_domain("baz.com")
                .expect("present")
                .pattern(),
            "baz.com/([^/]+/)?purchase"
        );
    }

    #[test]
    fn test_get_skip_add_to_cart_pattern_for_domain() {
        let mut data = populated();
        assert_eq!(
            data.get_skip_add_to_cart_pattern_for_domain("baz.com")
                .expect("present")
                .pattern(),
            "dummy-request-url"
        );
    }

    #[test]
    fn test_repopulate_hint_data() {
        let mut data = populated();
        assert_eq!(
            data.get_cart_page_url_pattern_for_domain("foo.com")
                .expect("present")
                .pattern(),
            "foo.com/([^/]+/)?cart"
        );
        assert_eq!(
            data.get_checkout_page_url_pattern_for_domain("bar.com")
                .expect("present")
                .pattern(),
            "bar.com/([^/]+/)?checkout"
        );
        assert_eq!(
            data.get_purchase_page_url_pattern_for_domain("baz.com")
                .expect("present")
                .pattern(),
            "baz.com/([^/]+/)?purchase"
        );

        assert!(data.populate_data_from_component(
            r#"
      {
          "qux.com": {
              "purchase_url_regex" : "qux.com/([^/]+/)?purchase"
          }
      }
  "#,
            GLOBAL_HEURISTICS_JSON_DATA,
            "",
            ""
        ));
        assert!(data
            .get_cart_page_url_pattern_for_domain("foo.com")
            .is_none());
        assert!(data
            .get_checkout_page_url_pattern_for_domain("bar.com")
            .is_none());
        assert!(data
            .get_purchase_page_url_pattern_for_domain("baz.com")
            .is_none());
        assert_eq!(
            data.get_purchase_page_url_pattern_for_domain("qux.com")
                .expect("present")
                .pattern(),
            "qux.com/([^/]+/)?purchase"
        );
    }

    #[test]
    fn test_get_hint_heuristics_json_for_domain() {
        let mut data = CommerceHeuristicsData::new();
        let hint_heuristics_string = r#"
      {
          "foo.com":{
              "merchant_name":"Foo"
          },
          "bar.com":{}
      }
  "#;
        // The whitespace sequences with line breaks are removed, as
        // `CollapseWhitespaceASCII(text, true)` does.
        let foo_expected = r#"{"foo.com":{"merchant_name":"Foo"}}"#;

        assert!(data.populate_data_from_component(hint_heuristics_string, "{}", "", ""));
        assert_eq!(
            data.get_hint_heuristics_json_for_domain("foo.com")
                .as_deref(),
            Some(foo_expected)
        );
        assert!(data
            .get_hint_heuristics_json_for_domain("bar.com")
            .is_none());
    }

    #[test]
    fn test_get_global_heuristics_json() {
        let data = populated();
        assert_eq!(
            data.get_global_heuristics_json().as_deref(),
            Some(GLOBAL_HEURISTICS_JSON_DATA)
        );
    }

    #[test]
    fn test_get_product_id_extraction_json() {
        let mut data = CommerceHeuristicsData::new();
        assert!(data.populate_data_from_component("{}", "{}", "", ""));
        assert_eq!(data.get_product_id_extraction_json(), "");

        assert!(data.populate_data_from_component("{}", "{}", "foo", "bar"));
        assert_eq!(data.get_product_id_extraction_json(), "foo");
    }

    #[test]
    fn test_get_cart_product_extraction_script() {
        let mut data = CommerceHeuristicsData::new();
        assert!(data.populate_data_from_component("{}", "{}", "", ""));
        assert_eq!(data.get_cart_product_extraction_script(), "");

        assert!(data.populate_data_from_component("{}", "{}", "foo", "bar"));
        assert_eq!(data.get_cart_product_extraction_script(), "bar");
    }

    #[test]
    fn test_get_discount_fetch_delay() {
        let mut data = CommerceHeuristicsData::new();
        assert!(data.populate_data_from_component("{}", "{}", "", ""));
        assert!(data.get_discount_fetch_delay().is_none());

        assert!(data.populate_data_from_component(
            HINT_HEURISTICS_JSON_DATA,
            GLOBAL_HEURISTICS_JSON_DATA,
            "",
            ""
        ));
        assert_eq!(
            data.get_discount_fetch_delay(),
            Some(TimeDelta::from_hours(10))
        );
    }
}
