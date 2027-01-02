// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_search/consent_kit/consent_kit_url_builder.h`
//! and `.cc`.
//!
//! The URL is built from a `PrivacyPrimitiveConfig` JSON array, which is sent in
//! the `ppc` query parameter. The locale is `base::i18n::LanguageTag`. No crate
//! has that type, so [`LanguageTag`] keeps only the tag string, which is all the
//! builder uses. [`get_known_language_tag`] takes the tag as given: the ICU
//! check of the C++ function is not in the tree.

use chromium_base::token::{Random, SystemRandom};
use chromium_base::value::Value;
use net_base_s1::url_util::append_query_parameter;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// The base URL of the consent page, and the one for the mobile WebView.
const CONSENT_KIT_BASE_URL: &str = "https://consent.google.com/signedin/landing";
const CONSENT_KIT_WEB_VIEW_BASE_URL: &str = "https://consent.google.com/signedin/embedded/landing";

/// `base::i18n::LanguageTag`, for the builder: the tag string only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTag {
    tag: String,
}

impl LanguageTag {
    /// `LanguageTag::tag_string`.
    pub fn tag_string(&self) -> &str {
        &self.tag
    }
}

/// `base::i18n::GetKnownLanguageTag`: the tag, as given.
pub fn get_known_language_tag(tag: &str) -> LanguageTag {
    LanguageTag {
        tag: tag.to_string(),
    }
}

/// Builds the ConsentKit URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentKitUrlBuilder {
    session_index: i32,
    locale: LanguageTag,
    flow_id: i32,
    product_id: i32,
    product_surface: i32,
    entrypoint_id: String,
    is_dark_mode: bool,
    use_web_view_endpoint: bool,
    host_origins: Vec<String>,
}

impl Default for ConsentKitUrlBuilder {
    fn default() -> Self {
        Self {
            session_index: 0,
            locale: get_known_language_tag("en-US"),
            flow_id: 0,
            product_id: 0,
            product_surface: 0,
            entrypoint_id: String::new(),
            is_dark_mode: false,
            use_web_view_endpoint: false,
            host_origins: vec![
                "chrome-untrusted://drive-picker-host".to_string(),
                "chrome://drive-picker-host".to_string(),
            ],
        }
    }
}

impl ConsentKitUrlBuilder {
    /// Creates a builder with the defaults of the C++ class.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the user's session index (for example 0 or 1).
    pub fn set_session_index(&mut self, session_index: i32) {
        self.session_index = session_index;
    }

    /// Sets the locale (for example "en-US").
    pub fn set_locale(&mut self, locale: LanguageTag) {
        self.locale = locale;
    }

    pub fn set_flow_id(&mut self, flow_id: i32) {
        self.flow_id = flow_id;
    }

    pub fn set_product_id(&mut self, product_id: i32) {
        self.product_id = product_id;
    }

    pub fn set_product_surface(&mut self, product_surface: i32) {
        self.product_surface = product_surface;
    }

    pub fn set_entrypoint_id(&mut self, entrypoint_id: &str) {
        self.entrypoint_id = entrypoint_id.to_string();
    }

    /// Sets the allowed host origins for the handshake. Ignored when
    /// [`Self::set_use_web_view_endpoint`] is true.
    pub fn set_host_origins(&mut self, host_origins: Vec<String>) {
        self.host_origins = host_origins;
    }

    /// Sets whether the dialog should render in dark mode.
    pub fn set_dark_mode(&mut self, is_dark_mode: bool) {
        self.is_dark_mode = is_dark_mode;
    }

    /// Selects the mobile endpoint, which is loaded top-level in a WebView.
    pub fn set_use_web_view_endpoint(&mut self, use_web_view_endpoint: bool) {
        self.use_web_view_endpoint = use_web_view_endpoint;
    }

    /// Builds the ConsentKit URL.
    ///
    /// Each call draws a new random session ID, as `Uuid::GenerateRandomV4()`
    /// does in the C++ code.
    pub fn build(&self) -> GURL {
        // The 0-indexed JSPB arrays of the PrivacyPrimitiveConfig, in the wire
        // format of the ConsentKit server:
        //   0: FlowParams [flow_id]
        //   1: ProductEntryPoint [product_id, product_surface, entrypoint_id]
        //   2: SessionInfo [[null, null, session_id]]
        //   3: PresentationParams [locale, color_theme]
        //   4: WebPlatformParams [[session_index], integration_type]
        // The colour theme is 1 for light and 2 for dark. The integration type 1 is
        // WEB_SEARCH_EMBEDDED.
        let session_id = generate_random_v4_uuid(&SystemRandom);
        let config = Value::List(vec![
            Value::List(vec![Value::Int(self.flow_id)]),
            Value::List(vec![
                Value::Int(self.product_id),
                Value::Int(self.product_surface),
                Value::String(self.entrypoint_id.clone()),
            ]),
            Value::List(vec![Value::List(vec![
                Value::Null,
                Value::Null,
                Value::String(session_id),
            ])]),
            Value::List(vec![
                Value::String(self.locale.tag_string().to_string()),
                Value::Int(if self.is_dark_mode { 2 } else { 1 }),
            ]),
            Value::List(vec![
                Value::List(vec![Value::Int(self.session_index)]),
                Value::Int(1),
            ]),
        ]);
        // The JSON writer of the C++ code fails only on non-finite doubles, and this
        // configuration has none.
        let json_config = config.to_json();

        let deps = Url::default();
        let base = if self.use_web_view_endpoint {
            CONSENT_KIT_WEB_VIEW_BASE_URL
        } else {
            CONSENT_KIT_BASE_URL
        };
        let mut url = gurl(base);
        url = append_query_parameter(&deps, &url, "ppc", &json_config);
        url = append_query_parameter(&deps, &url, "authuser", &self.session_index.to_string());
        url = append_query_parameter(&deps, &url, "hl", self.locale.tag_string());
        if !self.use_web_view_endpoint {
            for origin in &self.host_origins {
                url = append_query_parameter(&deps, &url, "origin", origin);
            }
        }
        url = append_query_parameter(&deps, &url, "allowNonWebView", "true");
        if self.is_dark_mode {
            url = append_query_parameter(&deps, &url, "theme", "2");
            url = append_query_parameter(&deps, &url, "color_scheme", "dark");
        } else {
            url = append_query_parameter(&deps, &url, "theme", "1");
            url = append_query_parameter(&deps, &url, "color_scheme", "light");
        }
        url
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: 122 random bits, with
/// the version and variant bits set, in the 8-4-4-4-12 lowercase form.
fn generate_random_v4_uuid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_mut(8) {
        let word = random.next_u64().to_le_bytes();
        chunk.copy_from_slice(&word[..chunk.len()]);
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut out = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests;
