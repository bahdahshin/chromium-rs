// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TemplateURLData`, from `components/search_engines/template_url_data.h` and
//! `.cc`.
//!
//! The data of a search engine. A `TemplateURLData` is built with the fields
//! that are wanted, and then used to create a `TemplateURL`, which is not in
//! this crate.
//!
//! The C++ `std::string` fields are `Vec<u8>`, and the `std::u16string` fields
//! are `Vec<u16>`, so that the bytes that come from outside are kept as they
//! are. `GURL` is the `url-s2` type.

use std::collections::BTreeMap;

use chromium_base::pickle::Pickle;
use chromium_base::time::{Clock, Time};
use chromium_base::token::Random;
use chromium_base::value::Value;
use components_bookmarks_s2::base_uuid::Uuid;
use components_leveldb_proto_s2::keyword_search_term_util::collapse_whitespace;
use components_policy_s2::search_engines::regulatory_extension_type::RegulatoryExtensionType;
use components_policy_s2::search_engines::template_url_id::{
    TemplateUrlId, INVALID_TEMPLATE_URL_ID,
};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use third_party_api::icu::TextServices;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `TemplateURLData::Hash`: a versioned SHA-256 of the data (1 version byte and
/// the 32-byte digest).
pub type Hash = [u8; 33];

/// `TemplateURLData::RegulatoryExtension`: one variant of an extension, with
/// its search and suggest parameters. The C++ struct is generated from the
/// prepopulated engines data, which is not in the source tree of this crate.
/// The fields are the ones that the code and the tests use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegulatoryExtension {
    /// The variant the parameters are for.
    pub variant: RegulatoryExtensionType,
    /// The search parameters.
    pub search_params: Vec<u8>,
    /// The suggest parameters.
    pub suggest_params: Vec<u8>,
}

/// `TemplateURLData::PolicyOrigin`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PolicyOrigin {
    /// Not created by a policy.
    #[default]
    NoPolicy = 0,
    /// Created by the default search provider policy.
    DefaultSearchProvider = 1,
    /// Created by the site search policy.
    SiteSearch = 2,
    /// Created by the enterprise search aggregator policy.
    SearchAggregator = 3,
}

/// `TemplateURLData::ActiveStatus`. Active entries can be invoked by keyword
/// from the omnibox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveStatus {
    /// The default value when a search engine is auto-added.
    #[default]
    Unspecified = 0,
    /// The search engine is active.
    True = 1,
    /// The user has deactivated the search engine.
    False = 2,
}

/// The arguments of the C++ constructor that takes the fields of a prepopulated
/// engine. The C++ takes them as positional parameters, which are named here.
#[derive(Clone, Debug, Default)]
pub struct PrepopulatedArgs {
    /// `name`: the short name.
    pub name: Vec<u16>,
    /// `keyword`.
    pub keyword: Vec<u16>,
    /// `search_url`: the raw search URL. It must not be empty.
    pub search_url: Vec<u8>,
    /// `suggest_url`.
    pub suggest_url: Vec<u8>,
    /// `image_url`.
    pub image_url: Vec<u8>,
    /// `image_translate_url`.
    pub image_translate_url: Vec<u8>,
    /// `new_tab_url`.
    pub new_tab_url: Vec<u8>,
    /// `contextual_search_url`.
    pub contextual_search_url: Vec<u8>,
    /// `logo_url`.
    pub logo_url: Vec<u8>,
    /// `doodle_url`.
    pub doodle_url: Vec<u8>,
    /// `search_url_post_params`.
    pub search_url_post_params: Vec<u8>,
    /// `suggest_url_post_params`.
    pub suggest_url_post_params: Vec<u8>,
    /// `image_url_post_params`.
    pub image_url_post_params: Vec<u8>,
    /// `image_translate_source_language_param_key`.
    pub image_translate_source_language_param_key: Vec<u8>,
    /// `image_translate_target_language_param_key`.
    pub image_translate_target_language_param_key: Vec<u8>,
    /// `search_intent_params`.
    pub search_intent_params: Vec<Vec<u8>>,
    /// `favicon_url`.
    pub favicon_url: Vec<u8>,
    /// `encoding`: pushed as the only input encoding, even if empty.
    pub encoding: Vec<u8>,
    /// `image_search_branding_label`.
    pub image_search_branding_label: Vec<u16>,
    /// `alternate_urls_list`: each string entry is added to the alternate URLs.
    /// Other entries are skipped.
    pub alternate_urls_list: Vec<Value>,
    /// `preconnect_to_search_url`.
    pub preconnect_to_search_url: bool,
    /// `prefetch_likely_navigations`.
    pub prefetch_likely_navigations: bool,
    /// `send_x_geo_header`.
    pub send_x_geo_header: bool,
    /// `prepopulate_id`.
    pub prepopulate_id: i32,
    /// `reg_extensions`. Each variant must be unique.
    pub reg_extensions: Vec<RegulatoryExtension>,
}

/// `TemplateURLData`: the data of a search engine.
#[derive(Clone, Debug)]
pub struct TemplateURLData {
    /// Optional additional raw URLs.
    pub suggestions_url: Vec<u8>,
    /// `image_url`.
    pub image_url: Vec<u8>,
    /// `image_translate_url`.
    pub image_translate_url: Vec<u8>,
    /// `new_tab_url`.
    pub new_tab_url: Vec<u8>,
    /// `contextual_search_url`.
    pub contextual_search_url: Vec<u8>,
    /// Optional URL for the logo.
    pub logo_url: GURL,
    /// Optional URL for the Doodle.
    pub doodle_url: GURL,
    /// Comma-separated post parameters of the search URL.
    pub search_url_post_params: Vec<u8>,
    /// Comma-separated post parameters of the suggest URL.
    pub suggestions_url_post_params: Vec<u8>,
    /// Comma-separated post parameters of the image URL.
    pub image_url_post_params: Vec<u8>,
    /// The key of the parameter for the source language of an image
    /// translation.
    pub image_translate_source_language_param_key: Vec<u8>,
    /// The key of the parameter for the target language of an image
    /// translation.
    pub image_translate_target_language_param_key: Vec<u8>,
    /// Brand name used for image search queries. If not set, the short name is
    /// used.
    pub image_search_branding_label: Vec<u16>,
    /// The parameters that make up the canonical search URL besides the terms.
    pub search_intent_params: Vec<Vec<u8>>,
    /// Favicon for the TemplateURL.
    pub favicon_url: GURL,
    /// URL to the OSD file this came from. May be empty.
    pub originating_url: GURL,
    /// Whether auto-modification code may replace this TemplateURL.
    pub safe_for_autoreplace: bool,
    /// The supported encodings of the search terms. Empty means UTF-8.
    pub input_encodings: Vec<Vec<u8>>,
    /// The unique identifier of this TemplateURL, set by the service.
    pub id: TemplateUrlId,
    /// The creation date. This may be 0, which means it is not known.
    pub date_created: Time,
    /// The last time a user modified this TemplateURL.
    pub last_modified: Time,
    /// The last time this TemplateURL was visited.
    pub last_visited: Time,
    /// Whether the administrator created this TemplateURL by policy.
    pub policy_origin: PolicyOrigin,
    /// Whether the policy forces this TemplateURL to be used.
    pub enforced_by_policy: bool,
    /// The regulatory program that supplies this definition.
    pub regulatory_origin: RegulatoryExtensionType,
    /// Whether the Omnibox should promote this TemplateURL with the starter
    /// pack.
    pub featured_by_policy: bool,
    /// How often the TemplateURL was explicitly used to load a URL.
    pub usage_count: i32,
    /// The prepopulate ID. It is greater than 0 for prepopulated engines.
    pub prepopulate_id: i32,
    /// The post-migration engine's prepopulate ID, or 0.
    pub migrate_to_id: i32,
    /// The primary unique identifier for Sync.
    pub sync_guid: Vec<u8>,
    /// Extra URL patterns to extract search terms from a URL.
    pub alternate_urls: Vec<Vec<u8>>,
    /// The regulatory extensions, keyed by variant. The C++ keeps pointers to
    /// the extensions of the caller. Here each extension is copied.
    pub regulatory_extensions: BTreeMap<RegulatoryExtensionType, RegulatoryExtension>,
    /// Whether a connection to the search URL is made when this is the default.
    pub preconnect_to_search_url: bool,
    /// Whether the client may prefetch likely searches. This is experimental.
    pub prefetch_likely_navigations: bool,
    /// Whether this engine receives the X-Geo geolocation header.
    pub send_x_geo_header: bool,
    /// Whether this entry is active.
    pub is_active: ActiveStatus,
    /// The starter pack ID. It is greater than 0 for starter pack engines.
    pub starter_pack_id: i32,
    /// The short name. It is private in C++, so that the setters keep it
    /// non-empty. Read it with [`TemplateURLData::short_name`].
    short_name: Vec<u16>,
    /// The keyword. It is private in C++. Read it with
    /// [`TemplateURLData::keyword`].
    keyword: Vec<u16>,
    /// The raw URL. It is private in C++. Read it with
    /// [`TemplateURLData::url`].
    url: Vec<u8>,
}

/// `GenerateGUID(prepopulate_id, starter_pack_id)`: a GUID that is random,
/// except for built-in search engines, which get a fixed one from their IDs.
fn generate_guid(random: &dyn Random, prepopulate_id: i32, starter_pack_id: i32) -> Vec<u8> {
    let guid = if prepopulate_id > 0 && prepopulate_id <= 1000 {
        // IDs above 1000 are reserved for distribution custom engines.
        format!("485bf7d3-0215-45af-87dc-538868{prepopulate_id:06}")
    } else if starter_pack_id > 0 {
        format!("ec205736-edd7-4022-a9a3-b431fc{starter_pack_id:06}")
    } else {
        random_guid(random)
    };
    debug_assert!(Uuid::parse_lowercase(&guid).is_valid());
    guid.into_bytes()
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`. The 16 random bytes
/// come from two draws of `random`.
fn random_guid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_le_bytes());
    Uuid::generate_random_v4(bytes).as_lowercase_string()
}

/// `base::RemoveChars(keyword, kWhitespaceUTF16)` tests the characters of
/// `kWhitespaceUTF16`, which are `WHITESPACE_UNICODE` in
/// `base/strings/whitespace_constants.h`.
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `EstimateMemoryUsage(std::string)` for a string with `capacity` bytes.
fn estimate_bytes(capacity: usize) -> usize {
    capacity.saturating_add(1)
}

/// `EstimateMemoryUsage(std::u16string)` for `capacity` units.
fn estimate_u16(capacity: usize) -> usize {
    capacity.saturating_add(1).saturating_mul(2)
}

/// `EstimateMemoryUsage(std::vector<std::string>)`: the array of
/// `sizeof(std::string)` (32 bytes on the platforms this crate targets) for
/// each capacity slot, plus the strings.
fn estimate_vec_of_bytes(items: &[Vec<u8>], capacity: usize) -> usize {
    const SIZEOF_STRING: usize = 32;
    let mut res = SIZEOF_STRING.saturating_mul(capacity);
    for item in items {
        res = res.saturating_add(estimate_bytes(item.capacity()));
    }
    res
}

impl TemplateURLData {
    /// `TemplateURLData()`: the default constructor. It sets the date fields to
    /// `clock.now()`, the sync GUID to a random one, and the keyword and URL to
    /// placeholders, as the C++ does. `random` supplies the GUID.
    pub fn new(clock: &dyn Clock, random: &dyn Random) -> Self {
        let now = clock.now();
        Self {
            suggestions_url: Vec::new(),
            image_url: Vec::new(),
            image_translate_url: Vec::new(),
            new_tab_url: Vec::new(),
            contextual_search_url: Vec::new(),
            logo_url: GURL::default(),
            doodle_url: GURL::default(),
            search_url_post_params: Vec::new(),
            suggestions_url_post_params: Vec::new(),
            image_url_post_params: Vec::new(),
            image_translate_source_language_param_key: Vec::new(),
            image_translate_target_language_param_key: Vec::new(),
            image_search_branding_label: Vec::new(),
            search_intent_params: Vec::new(),
            favicon_url: GURL::default(),
            originating_url: GURL::default(),
            safe_for_autoreplace: false,
            input_encodings: Vec::new(),
            id: INVALID_TEMPLATE_URL_ID,
            date_created: now,
            last_modified: now,
            last_visited: Time::default(),
            policy_origin: PolicyOrigin::NoPolicy,
            enforced_by_policy: false,
            regulatory_origin: RegulatoryExtensionType::Default,
            featured_by_policy: false,
            usage_count: 0,
            prepopulate_id: 0,
            migrate_to_id: 0,
            sync_guid: random_guid(random).into_bytes(),
            alternate_urls: Vec::new(),
            regulatory_extensions: BTreeMap::new(),
            preconnect_to_search_url: false,
            prefetch_likely_navigations: false,
            send_x_geo_header: false,
            is_active: ActiveStatus::Unspecified,
            starter_pack_id: 0,
            short_name: Vec::new(),
            keyword: "dummy".encode_utf16().collect(),
            url: b"x".to_vec(),
        }
    }

    /// The constructor for prepopulated engines. `text` lowercases the keyword,
    /// and `random` supplies the sync GUID when the engine is not built in. The
    /// date fields are null, and `safe_for_autoreplace` is true, as in the C++
    /// constructor.
    ///
    /// The C++ `DCHECK`s on an empty keyword or search URL, and on a duplicate
    /// regulatory variant, are `debug_assert!`s here.
    pub fn from_prepopulated(
        args: PrepopulatedArgs,
        text: &dyn TextServices,
        random: &dyn Random,
    ) -> Self {
        let mut data = Self {
            suggestions_url: args.suggest_url.clone(),
            image_url: args.image_url.clone(),
            image_translate_url: args.image_translate_url.clone(),
            new_tab_url: args.new_tab_url.clone(),
            contextual_search_url: args.contextual_search_url.clone(),
            logo_url: GURL::from_bytes(&Url::default(), &args.logo_url),
            doodle_url: GURL::from_bytes(&Url::default(), &args.doodle_url),
            search_url_post_params: args.search_url_post_params.clone(),
            suggestions_url_post_params: args.suggest_url_post_params.clone(),
            image_url_post_params: args.image_url_post_params.clone(),
            image_translate_source_language_param_key: args
                .image_translate_source_language_param_key
                .clone(),
            image_translate_target_language_param_key: args
                .image_translate_target_language_param_key
                .clone(),
            image_search_branding_label: args.image_search_branding_label.clone(),
            search_intent_params: args.search_intent_params.clone(),
            favicon_url: GURL::from_bytes(&Url::default(), &args.favicon_url),
            originating_url: GURL::default(),
            safe_for_autoreplace: true,
            input_encodings: Vec::new(),
            id: INVALID_TEMPLATE_URL_ID,
            date_created: Time::default(),
            last_modified: Time::default(),
            last_visited: Time::default(),
            policy_origin: PolicyOrigin::NoPolicy,
            enforced_by_policy: false,
            regulatory_origin: RegulatoryExtensionType::Default,
            featured_by_policy: false,
            usage_count: 0,
            prepopulate_id: args.prepopulate_id,
            migrate_to_id: 0,
            sync_guid: generate_guid(random, args.prepopulate_id, 0),
            alternate_urls: Vec::new(),
            regulatory_extensions: BTreeMap::new(),
            preconnect_to_search_url: args.preconnect_to_search_url,
            prefetch_likely_navigations: args.prefetch_likely_navigations,
            send_x_geo_header: args.send_x_geo_header,
            is_active: ActiveStatus::Unspecified,
            starter_pack_id: 0,
            short_name: Vec::new(),
            keyword: Vec::new(),
            url: Vec::new(),
        };
        data.set_short_name(&args.name);
        data.set_keyword(&args.keyword, text);
        data.set_url(args.search_url.clone());
        data.input_encodings.push(args.encoding.clone());
        for entry in &args.alternate_urls_list {
            if let Value::String(alternate_url) = entry {
                debug_assert!(!alternate_url.is_empty());
                data.alternate_urls.push(alternate_url.as_bytes().to_vec());
            }
        }
        for extension in args.reg_extensions {
            let variant = extension.variant;
            let previous = data.regulatory_extensions.insert(variant, extension);
            debug_assert!(previous.is_none(), "duplicate regulatory variant");
        }
        data
    }

    /// `SetShortName`: removes tabs, carriage returns and the like, which would
    /// corrupt the display, as `CollapseWhitespace(name, true)` does.
    pub fn set_short_name(&mut self, short_name: &[u16]) {
        self.short_name = collapse_whitespace(short_name, true);
    }

    /// `short_name()`.
    pub fn short_name(&self) -> &[u16] {
        &self.short_name
    }

    /// `SetKeyword`: lowercases the keyword with `text`, then removes the
    /// whitespace of it. `keyword` must not be empty.
    pub fn set_keyword(&mut self, keyword: &[u16], text: &dyn TextServices) {
        debug_assert!(!keyword.is_empty());
        // Keywords are lower case, because case sensitive matching is confusing.
        let lowered = text.to_lower(keyword);
        // The omnibox does not handle whitespace in keywords.
        self.keyword = lowered
            .into_iter()
            .filter(|&c| !is_unicode_whitespace(c))
            .collect();
    }

    /// `keyword()`.
    pub fn keyword(&self) -> &[u16] {
        &self.keyword
    }

    /// `SetURL`. `url` must not be empty.
    pub fn set_url(&mut self, url: Vec<u8>) {
        debug_assert!(!url.is_empty());
        self.url = url;
    }

    /// `url()`: the raw URL.
    pub fn url(&self) -> &[u8] {
        &self.url
    }

    /// `GenerateHash()`: the hash of the ID, URL, keyword, policy flag and
    /// starter pack ID. `id` must be valid. The digest is `primitives`' SHA-256
    /// of the pickle, as `crypto::hash::Sha256` computes it.
    pub fn generate_hash(&self, primitives: &dyn Primitives) -> Hash {
        debug_assert!(!self.url.is_empty());
        debug_assert!(self.id.is_valid());
        let mut pickle = Pickle::new();
        // `WriteInt64(id.value())`: eight little-endian bytes.
        pickle.write_u64(self.id.get_unsafe_value() as u64);
        pickle.write_string(&self.url);
        pickle.write_string16(&self.keyword);
        pickle.write_bool(self.enforced_by_policy);
        pickle.write_int(self.starter_pack_id);
        // The version byte, then the digest.
        const HASH_VERSION: u8 = 2;
        let mut result: Hash = [0; 33];
        result[0] = HASH_VERSION;
        let digest = sha256(primitives, &pickle.as_bytes());
        result[1..].copy_from_slice(&digest);
        result
    }

    /// `GenerateSyncGUID()`: recomputes `sync_guid` with the same rule as the
    /// constructor.
    pub fn generate_sync_guid(&mut self, random: &dyn Random) {
        self.sync_guid = generate_guid(random, self.prepopulate_id, self.starter_pack_id);
    }

    /// `EstimateMemoryUsage()`: the same fields as C++, with Rust capacities.
    pub fn estimate_memory_usage(&self) -> usize {
        let mut res = 0;
        res += estimate_bytes(self.suggestions_url.capacity());
        res += estimate_bytes(self.image_url.capacity());
        res += estimate_bytes(self.new_tab_url.capacity());
        res += estimate_bytes(self.contextual_search_url.capacity());
        res += self.logo_url.estimate_memory_usage();
        res += self.doodle_url.estimate_memory_usage();
        res += estimate_bytes(self.search_url_post_params.capacity());
        res += estimate_bytes(self.suggestions_url_post_params.capacity());
        res += estimate_bytes(self.image_url_post_params.capacity());
        res += self.favicon_url.estimate_memory_usage();
        res += estimate_u16(self.image_search_branding_label.capacity());
        res += self.originating_url.estimate_memory_usage();
        res += estimate_vec_of_bytes(&self.input_encodings, self.input_encodings.capacity());
        res += estimate_bytes(self.sync_guid.capacity());
        res += estimate_vec_of_bytes(&self.alternate_urls, self.alternate_urls.capacity());
        res += estimate_u16(self.short_name.capacity());
        res += estimate_u16(self.keyword.capacity());
        res += estimate_bytes(self.url.capacity());
        res
    }

    /// `CreatedByPolicy()`.
    pub fn created_by_policy(&self) -> bool {
        self.policy_origin != PolicyOrigin::NoPolicy
    }

    /// `CreatedByDefaultSearchProviderPolicy()`.
    pub fn created_by_default_search_provider_policy(&self) -> bool {
        self.policy_origin == PolicyOrigin::DefaultSearchProvider
    }

    /// `CreatedByNonDefaultSearchProviderPolicy()`: created by a policy, but
    /// not by the default search provider policy.
    pub fn created_by_non_default_search_provider_policy(&self) -> bool {
        self.created_by_policy() && !self.created_by_default_search_provider_policy()
    }

    /// `CreatedByEnterpriseSearchAggregatorPolicy()`.
    pub fn created_by_enterprise_search_aggregator_policy(&self) -> bool {
        self.policy_origin == PolicyOrigin::SearchAggregator
    }

    /// `CreatedBySiteSearchPolicy()`.
    pub fn created_by_site_search_policy(&self) -> bool {
        self.policy_origin == PolicyOrigin::SiteSearch
    }

    /// `CreatedByRegulatoryProgram()`.
    pub fn created_by_regulatory_program(&self) -> bool {
        self.regulatory_origin != RegulatoryExtensionType::Default
    }
}

impl PartialEq for TemplateURLData {
    /// `operator==`, which is defaulted in C++. `GURL` compares by its
    /// specification.
    fn eq(&self, other: &Self) -> bool {
        self.suggestions_url == other.suggestions_url
            && self.image_url == other.image_url
            && self.image_translate_url == other.image_translate_url
            && self.new_tab_url == other.new_tab_url
            && self.contextual_search_url == other.contextual_search_url
            && self.logo_url.spec() == other.logo_url.spec()
            && self.doodle_url.spec() == other.doodle_url.spec()
            && self.search_url_post_params == other.search_url_post_params
            && self.suggestions_url_post_params == other.suggestions_url_post_params
            && self.image_url_post_params == other.image_url_post_params
            && self.image_translate_source_language_param_key
                == other.image_translate_source_language_param_key
            && self.image_translate_target_language_param_key
                == other.image_translate_target_language_param_key
            && self.image_search_branding_label == other.image_search_branding_label
            && self.search_intent_params == other.search_intent_params
            && self.favicon_url.spec() == other.favicon_url.spec()
            && self.originating_url.spec() == other.originating_url.spec()
            && self.safe_for_autoreplace == other.safe_for_autoreplace
            && self.input_encodings == other.input_encodings
            && self.id == other.id
            && self.date_created == other.date_created
            && self.last_modified == other.last_modified
            && self.last_visited == other.last_visited
            && self.policy_origin == other.policy_origin
            && self.enforced_by_policy == other.enforced_by_policy
            && self.regulatory_origin == other.regulatory_origin
            && self.featured_by_policy == other.featured_by_policy
            && self.usage_count == other.usage_count
            && self.prepopulate_id == other.prepopulate_id
            && self.migrate_to_id == other.migrate_to_id
            && self.sync_guid == other.sync_guid
            && self.alternate_urls == other.alternate_urls
            && self.regulatory_extensions == other.regulatory_extensions
            && self.preconnect_to_search_url == other.preconnect_to_search_url
            && self.prefetch_likely_navigations == other.prefetch_likely_navigations
            && self.send_x_geo_header == other.send_x_geo_header
            && self.is_active == other.is_active
            && self.starter_pack_id == other.starter_pack_id
            && self.short_name == other.short_name
            && self.keyword == other.keyword
            && self.url == other.url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{AsciiTextServices, FakeClock, FakeRandom};
    use chromium_base::value::Value;

    /// `BuildTestTemplateURLData` in the C++ test: a prepopulated engine with
    /// the given ID and extensions, and no other data.
    fn build_test_template_url_data(
        id: i32,
        reg_extensions: Vec<RegulatoryExtension>,
    ) -> TemplateURLData {
        let args = PrepopulatedArgs {
            name: "shortname".encode_utf16().collect(),
            keyword: "keyword".encode_utf16().collect(),
            search_url: b"https://cs.chromium.org".to_vec(),
            prepopulate_id: id,
            reg_extensions,
            ..Default::default()
        };
        TemplateURLData::from_prepopulated(args, &AsciiTextServices, &FakeRandom::new(7))
    }

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn send_x_geo_header_default() {
        let data = TemplateURLData::new(&FakeClock, &FakeRandom::new(1));
        // Default value is false.
        assert!(!data.send_x_geo_header);
    }

    #[test]
    fn trim() {
        let mut data = build_test_template_url_data(0, Vec::new());
        assert_eq!(data.short_name(), u16s("shortname").as_slice());
        assert_eq!(data.keyword(), u16s("keyword").as_slice());
        data.set_short_name(&u16s(" othershortname "));
        data.set_keyword(&u16s(" otherkeyword "), &AsciiTextServices);
        assert_eq!(data.short_name(), u16s("othershortname").as_slice());
        assert_eq!(data.keyword(), u16s("otherkeyword").as_slice());
        data.set_keyword(&u16s(" other other keyword "), &AsciiTextServices);
        assert_eq!(data.keyword(), u16s("otherotherkeyword").as_slice());
    }

    #[test]
    fn accept_known_regulatory_keywords() {
        let extensions = vec![
            RegulatoryExtension {
                variant: RegulatoryExtensionType::Default,
                search_params: b"default_search".to_vec(),
                suggest_params: b"default_suggest".to_vec(),
            },
            RegulatoryExtension {
                variant: RegulatoryExtensionType::AndroidEea,
                search_params: b"android_eea_search".to_vec(),
                suggest_params: b"android_eea_suggest".to_vec(),
            },
        ];
        let data = build_test_template_url_data(0, extensions);
        let default = &data.regulatory_extensions[&RegulatoryExtensionType::Default];
        assert_eq!(default.search_params, b"default_search");
        assert_eq!(default.suggest_params, b"default_suggest");
        let eea = &data.regulatory_extensions[&RegulatoryExtensionType::AndroidEea];
        assert_eq!(eea.search_params, b"android_eea_search");
        assert_eq!(eea.suggest_params, b"android_eea_suggest");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn duplicate_regulatory_keywords() {
        let duplicate_data = vec![
            RegulatoryExtension {
                variant: RegulatoryExtensionType::Default,
                search_params: b"default_data".to_vec(),
                suggest_params: Vec::new(),
            },
            RegulatoryExtension {
                variant: RegulatoryExtensionType::Default,
                search_params: b"android_eea_data".to_vec(),
                suggest_params: Vec::new(),
            },
        ];
        build_test_template_url_data(0, duplicate_data);
    }

    #[test]
    fn prepopulated_active_status() {
        // A new TemplateURLData is kUnspecified by default.
        let data1 = TemplateURLData::new(&FakeClock, &FakeRandom::new(1));
        assert_eq!(data1.prepopulate_id, 0);
        assert_eq!(data1.is_active, ActiveStatus::Unspecified);

        let data2 = build_test_template_url_data(0, Vec::new());
        assert_eq!(data2.prepopulate_id, 0);
        assert_eq!(data2.is_active, ActiveStatus::Unspecified);

        // Prepopulated engines also start as kUnspecified.
        let data3 = build_test_template_url_data(1, Vec::new());
        assert_eq!(data3.prepopulate_id, 1);
        assert_eq!(data3.is_active, ActiveStatus::Unspecified);
    }

    #[test]
    fn prepopulated_sets_safe_for_autoreplace_and_encoding() {
        let data = build_test_template_url_data(0, Vec::new());
        assert!(data.safe_for_autoreplace);
        assert_eq!(data.input_encodings, vec![Vec::<u8>::new()]);
        assert_eq!(data.url(), b"https://cs.chromium.org");
        assert_eq!(data.id, INVALID_TEMPLATE_URL_ID);
    }

    #[test]
    fn built_in_guid_uses_prepopulate_id() {
        let data = build_test_template_url_data(5, Vec::new());
        assert_eq!(
            data.sync_guid,
            b"485bf7d3-0215-45af-87dc-538868000005".to_vec()
        );
    }

    #[test]
    fn starter_pack_guid_uses_starter_pack_id() {
        let mut data = TemplateURLData::new(&FakeClock, &FakeRandom::new(1));
        data.starter_pack_id = 13;
        data.generate_sync_guid(&FakeRandom::new(1));
        assert_eq!(
            data.sync_guid,
            b"ec205736-edd7-4022-a9a3-b431fc000013".to_vec()
        );
    }

    #[test]
    fn random_guid_is_a_valid_uuid() {
        let data = TemplateURLData::new(&FakeClock, &FakeRandom::new(42));
        let text = std::str::from_utf8(&data.sync_guid).unwrap_or_default();
        assert!(Uuid::parse_lowercase(text).is_valid());
    }

    #[test]
    fn alternate_urls_skip_non_strings() {
        let args = PrepopulatedArgs {
            name: u16s("n"),
            keyword: u16s("k"),
            search_url: b"https://a.test/?q={searchTerms}".to_vec(),
            alternate_urls_list: vec![
                Value::String("https://b.test/?q={searchTerms}".to_string()),
                Value::Int(3),
            ],
            ..Default::default()
        };
        let data =
            TemplateURLData::from_prepopulated(args, &AsciiTextServices, &FakeRandom::new(1));
        assert_eq!(
            data.alternate_urls,
            vec![b"https://b.test/?q={searchTerms}".to_vec()]
        );
    }

    #[test]
    fn set_keyword_lowercases_and_removes_whitespace() {
        let mut data = build_test_template_url_data(0, Vec::new());
        data.set_keyword(&u16s("ABC\u{3000}D"), &AsciiTextServices);
        assert_eq!(data.keyword(), u16s("abcd").as_slice());
    }

    #[test]
    fn generate_hash_has_version_byte_and_depends_on_id() {
        let primitives = crypto_s1::reference::ReferencePrimitives;
        let mut data = build_test_template_url_data(0, Vec::new());
        data.id = TemplateUrlId::from_unsafe_value(3);
        let hash = data.generate_hash(&primitives);
        assert_eq!(hash.len(), 33);
        assert_eq!(hash[0], 2);

        // The digest is of the pickle, so another ID gives another digest.
        data.id = TemplateUrlId::from_unsafe_value(4);
        assert_ne!(data.generate_hash(&primitives)[1..], hash[1..]);
        // And the same data gives the same hash.
        data.id = TemplateUrlId::from_unsafe_value(3);
        assert_eq!(data.generate_hash(&primitives), hash);
    }

    #[test]
    fn created_by_policy_flags() {
        let mut data = build_test_template_url_data(0, Vec::new());
        assert!(!data.created_by_policy());
        data.policy_origin = PolicyOrigin::DefaultSearchProvider;
        assert!(data.created_by_policy());
        assert!(data.created_by_default_search_provider_policy());
        assert!(!data.created_by_non_default_search_provider_policy());
        data.policy_origin = PolicyOrigin::SiteSearch;
        assert!(data.created_by_non_default_search_provider_policy());
        assert!(data.created_by_site_search_policy());
        data.policy_origin = PolicyOrigin::SearchAggregator;
        assert!(data.created_by_enterprise_search_aggregator_policy());
        data.regulatory_origin = RegulatoryExtensionType::AndroidEea;
        assert!(data.created_by_regulatory_program());
    }
}
