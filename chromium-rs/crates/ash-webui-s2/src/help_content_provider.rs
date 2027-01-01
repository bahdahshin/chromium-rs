// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/os_feedback_ui/backend/help_content_provider.{h,cc}`.
//!
//! The `os_feedback_ui.mojom` types that this file uses are not in
//! `chromium-mojom`, so they are defined here: [`HelpContentType`],
//! [`HelpContent`], [`SearchRequest`] and [`SearchResponse`]. Their `String16`
//! fields are `Vec<u16>`.
//!
//! The network is taken as [`SimpleUrlLoaderFactory`]. The API key is taken
//! as [`HelpContentEnvironment`], and the application locale as [`AppLocale`],
//! since `base::i18n::LanguageTag` is not in any crate.
//!
//! The `HelpContentProvider` mojo interface is bound through
//! `chromium_mojom::bindings`. Its receiver is bound to a small target that
//! holds a `Weak` reference, so the receiver does not keep the provider alive.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, JsonOptions, List, Value};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use net_base_s2::net_error_list::OK;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::simple_url_loader::{
    LoadResult, LoaderOptions, ResourceRequest, SimpleUrlLoaderFactory, TrafficAnnotation, Upload,
};

/// `kHelpContentProviderUrl`, followed by the API key.
const HELP_CONTENT_PROVIDER_URL: &str = "https://scone-pa.clients6.google.com/v1/search/list?key=";

/// `kGoogleSupportSiteUrl`.
const GOOGLE_SUPPORT_SITE_URL: &str = "https://support.google.com";

/// `kExtraItemsInRawResponse`: more items are requested, since some are in
/// other languages and are dropped.
const EXTRA_ITEMS_IN_RAW_RESPONSE: u32 = 10;

/// `kMaxBodySize`: 200 KiB. Five items take about 7 KB.
const MAX_BODY_SIZE: usize = 200 * 1024;

/// `kTrafficAnnotation`.
const TRAFFIC_ANNOTATION: TrafficAnnotation = TrafficAnnotation("help_content_provider");

/// `os_feedback_ui::mojom::HelpContentType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HelpContentType {
    #[default]
    Unknown,
    Article,
    Forum,
}

/// `os_feedback_ui::mojom::HelpContent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HelpContent {
    pub title: Vec<u16>,
    pub url: GURL,
    pub content_type: HelpContentType,
}

/// `os_feedback_ui::mojom::SearchRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchRequest {
    pub query: Vec<u16>,
    pub max_results: u32,
}

impl SearchRequest {
    /// `SearchRequest::New(query, max_results)`.
    pub fn new(query: &str, max_results: u32) -> Self {
        Self {
            query: query.encode_utf16().collect(),
            max_results,
        }
    }
}

/// `os_feedback_ui::mojom::SearchResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResponse {
    pub results: Vec<HelpContent>,
    pub total_results: u32,
}

/// `GetHelpContentsCallback`.
pub type GetHelpContentsCallback = Box<dyn FnOnce(SearchResponse)>;

/// The mojo interface `os_feedback_ui::mojom::HelpContentProvider`.
pub trait HelpContentProviderInterface {
    /// `GetHelpContents(request) => (response)`.
    fn get_help_contents(&self, request: SearchRequest, callback: GetHelpContentsCallback);
}

/// `base::i18n::LanguageTag`: the application locale.
pub trait AppLocale {
    /// `tag_string()`.
    fn tag_string(&self) -> &str;
    /// `language_subtag()`.
    fn language_subtag(&self) -> &str;
}

/// The API key that `google_apis::GetAPIKey()` returns.
pub trait HelpContentEnvironment {
    fn api_key(&self) -> String;
}

/// `ConvertSearchRequestToJson`.
pub fn convert_search_request_to_json(
    app_locale: &dyn AppLocale,
    is_child_account: bool,
    request: &SearchRequest,
) -> String {
    let mut requested_results = request
        .max_results
        .wrapping_add(EXTRA_ITEMS_IN_RAW_RESPONSE);
    // A child account needs more buffer: a few articles may remain when most
    // of the help content is community forum.
    if is_child_account {
        requested_results = requested_results.wrapping_add(EXTRA_ITEMS_IN_RAW_RESPONSE);
    }
    let mut request_dict = Dict::new();
    request_dict.insert("helpcenter".to_string(), Value::from("chromeos"));
    request_dict.insert(
        "query".to_string(),
        Value::from(String::from_utf16_lossy(&request.query)),
    );
    request_dict.insert("language".to_string(), Value::from(app_locale.tag_string()));
    request_dict.insert(
        "max_results".to_string(),
        Value::from(requested_results.to_string()),
    );
    Value::Dict(request_dict).to_json()
}

/// `ToHelpContentType`. The result type comes from `ContentType` of the
/// customer support content enums.
pub fn to_help_content_type(result_type: &str) -> HelpContentType {
    // The mappings are as in the C++, which marks them for confirmation.
    if result_type == "CT_ANSWER" {
        return HelpContentType::Article;
    }
    if result_type.contains("FORUM") {
        return HelpContentType::Forum;
    }
    HelpContentType::Unknown
}

/// `ExtractLanguage`: the language part of a locale, such as `en` for `en-gb`.
fn extract_language(locale: &str) -> &str {
    match locale.find('-') {
        Some(pos) => &locale[..pos],
        None => locale,
    }
}

/// `GetHelpContent`: one search item.
fn get_help_content(data: &Dict) -> HelpContent {
    let mut help_content = HelpContent::default();
    if let Some(title) = data.get("title").and_then(Value::as_str) {
        help_content.title = title.encode_utf16().collect();
    }
    if let Some(url) = data.get("url").and_then(Value::as_str) {
        // The url returned from search is relative or empty.
        help_content.url = if url.is_empty() || url.starts_with('/') {
            gurl(&format!("{GOOGLE_SUPPORT_SITE_URL}{url}"))
        } else {
            gurl(url)
        };
    }
    help_content.content_type = match data.get("resultType").and_then(Value::as_str) {
        Some(result_type) => to_help_content_type(result_type),
        None => HelpContentType::Unknown,
    };
    help_content
}

/// `PopulateSearchResponse`: fills `search_response` from a parsed response.
/// Items in a different language from the application locale are dropped.
/// At most `max_results` items are returned.
pub fn populate_search_response(
    app_locale: &dyn AppLocale,
    is_child_account: bool,
    max_results: u32,
    search_result: &Value,
    search_response: &mut SearchResponse,
) {
    let Some(dict) = search_result.as_dict() else {
        // The response JSON is not a dictionary.
        return;
    };

    // Extract totalResults. The C++ assigns an `int` to a `uint32_t`, which
    // wraps for a negative value.
    if let Some(total) = dict
        .get("totalResults")
        .and_then(Value::as_str)
        .and_then(string_to_int::<i32>)
    {
        search_response.total_results = total as u32;
    }

    // Extract resource.
    let Some(resources) = dict.get("resource").and_then(Value::as_list) else {
        return;
    };
    let expected_language = app_locale.language_subtag();
    // Extract HelpContents.
    populate_results(
        expected_language,
        is_child_account,
        max_results,
        resources,
        search_response,
    );
}

/// The loop of `PopulateSearchResponse` over the `resource` list.
fn populate_results(
    expected_language: &str,
    is_child_account: bool,
    max_results: u32,
    resources: &List,
    search_response: &mut SearchResponse,
) {
    for resource in resources {
        if search_response.results.len() == max_results as usize {
            break;
        }
        let Some(res_dict) = resource.as_dict() else {
            continue;
        };
        let Some(lang_str) = res_dict.get("language").and_then(Value::as_str) else {
            continue;
        };
        // Take items in the same language, regardless of the region. A child
        // account gets only articles.
        if expected_language == extract_language(lang_str) {
            let help_content = get_help_content(res_dict);
            if help_content.content_type == HelpContentType::Article || !is_child_account {
                search_response.results.push(help_content);
            }
        }
    }
}

/// `CreateResourceRequest`.
fn create_resource_request(api_key: &str) -> ResourceRequest {
    let mut resource_request = ResourceRequest {
        url: gurl(&format!("{HELP_CONTENT_PROVIDER_URL}{api_key}")),
        method: "POST".to_string(),
        // The redirect mode is not set, so redirects are followed.
        redirect_error: false,
        include_credentials: false,
        headers: Vec::new(),
    };
    resource_request.set_header("Content-Type", "application/json");
    resource_request
}

/// `IsLoaderSuccessful`: no net error and a 2xx response code.
fn is_loader_successful(result: &LoadResult) -> bool {
    if result.net_error != OK {
        return false;
    }
    // A missing response code means missing response info or headers.
    match result.response_code {
        Some(code) => (200..300).contains(&code),
        None => false,
    }
}

/// The state that the loader callbacks reach through a `Weak` reference.
struct Inner {
    app_locale: Box<dyn AppLocale>,
    is_child_account: bool,
    url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
    environment: Rc<dyn HelpContentEnvironment>,
    /// The requests in flight. The value is `None` while the request is
    /// starting. Dropping a value cancels its request.
    loaders: RefCell<BTreeMap<u64, Option<Box<dyn std::any::Any>>>>,
    next_request_id: Cell<u64>,
}

/// `HelpContentProvider` is responsible for handling the mojo call for
/// GetHelpContents.
pub struct HelpContentProvider {
    inner: Rc<Inner>,
    receiver: RefCell<Option<Receiver<dyn HelpContentProviderInterface>>>,
}

/// The target of the mojo receiver. It holds a `Weak` reference, so that the
/// receiver, which the provider owns, does not keep the provider alive.
struct ReceiverTarget {
    inner: Weak<Inner>,
}

impl HelpContentProviderInterface for ReceiverTarget {
    fn get_help_contents(&self, request: SearchRequest, callback: GetHelpContentsCallback) {
        if let Some(inner) = self.inner.upgrade() {
            get_help_contents_on(&inner, request, callback);
        }
    }
}

impl HelpContentProvider {
    /// Creates a provider for the application locale. The requests go through
    /// `url_loader_factory`, and the API key comes from `environment`.
    pub fn new(
        app_locale: Box<dyn AppLocale>,
        is_child_account: bool,
        url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
        environment: Rc<dyn HelpContentEnvironment>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                app_locale,
                is_child_account,
                url_loader_factory,
                environment,
                loaders: RefCell::new(BTreeMap::new()),
                next_request_id: Cell::new(0),
            }),
            receiver: RefCell::new(None),
        }
    }

    /// `GetHelpContents`: searches for help content and calls `callback` with
    /// the response. The response is empty when the request fails.
    pub fn get_help_contents(&self, request: SearchRequest, callback: GetHelpContentsCallback) {
        get_help_contents_on(&self.inner, request, callback);
    }

    /// `BindInterface`: binds `receiver` and resets any receiver bound before.
    pub fn bind_interface(&self, receiver: PendingReceiver<dyn HelpContentProviderInterface>) {
        // The old receiver is reset before the new one is bound.
        let old = self.receiver.borrow_mut().take();
        drop(old);
        let target: Rc<dyn HelpContentProviderInterface> = Rc::new(ReceiverTarget {
            inner: Rc::downgrade(&self.inner),
        });
        let bound = receiver.bind(target);
        *self.receiver.borrow_mut() = Some(bound);
    }

    /// Whether a receiver is bound.
    pub fn has_receiver(&self) -> bool {
        self.receiver.borrow().is_some()
    }
}

/// `GetHelpContents` on the shared state.
fn get_help_contents_on(
    inner: &Rc<Inner>,
    request: SearchRequest,
    callback: GetHelpContentsCallback,
) {
    let request_body =
        convert_search_request_to_json(inner.app_locale.as_ref(), inner.is_child_account, &request);
    let resource_request = create_resource_request(&inner.environment.api_key());
    let options = LoaderOptions {
        annotation: TRAFFIC_ANNOTATION,
        allow_http_error_results: false,
        upload: Some(Upload {
            data: request_body.into_bytes(),
            content_type: "application/json",
        }),
        max_retries: 0,
        retry_on_5xx: false,
        retry_on_network_change: false,
        max_body_size: Some(MAX_BODY_SIZE),
    };

    let request_id = inner.next_request_id.get();
    inner.next_request_id.set(request_id + 1);
    // The entry exists before the download starts, so that a result that
    // arrives at once finds it.
    inner.loaders.borrow_mut().insert(request_id, None);

    let max_results = request.max_results;
    let weak: Weak<Inner> = Rc::downgrade(inner);
    let on_complete: Box<dyn FnOnce(LoadResult)> = Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            on_help_content_search_response(&inner, request_id, max_results, callback, result);
        }
    });
    let handle =
        inner
            .url_loader_factory
            .download_to_string(resource_request, options, on_complete);

    let leftover = {
        let mut loaders = inner.loaders.borrow_mut();
        match loaders.get_mut(&request_id) {
            Some(slot) => {
                *slot = Some(handle);
                None
            }
            // The response arrived at once and its entry is gone.
            None => Some(handle),
        }
    };
    drop(leftover);
}

/// `OnHelpContentSearchResponse`.
fn on_help_content_search_response(
    inner: &Rc<Inner>,
    request_id: u64,
    max_results: u32,
    callback: GetHelpContentsCallback,
    result: LoadResult,
) {
    let mut response = SearchResponse::default();
    if is_loader_successful(&result) {
        if let Some(body) = result.response_body.as_deref() {
            // JSON is UTF-8. A body that is not UTF-8 does not parse.
            let parsed = std::str::from_utf8(body)
                .ok()
                .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
            if let Some(value) = parsed {
                populate_search_response(
                    inner.app_locale.as_ref(),
                    inner.is_child_account,
                    max_results,
                    &value,
                    &mut response,
                );
            }
        }
    }
    callback(response);

    // The loader is released after the callback, as the C++ bound loader is.
    let entry = inner.loaders.borrow_mut().remove(&request_id);
    drop(entry);
}
