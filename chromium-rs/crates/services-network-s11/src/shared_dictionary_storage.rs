// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_storage.{h,cc}`.
//!
//! The C++ class `SharedDictionaryStorage` is an abstract, reference-counted
//! interface. It is [`SharedDictionaryStorage`] here, generic over the URL
//! pattern engine `E` because the matcher of a dictionary is generic too. The
//! C++ static `MaybeCreateWriter` is [`maybe_create_writer`]. The two templates
//! in the header are [`get_matching_dictionary_from_dictionary_info_map`] and
//! [`find_registered_in_dictionary_info_map`]. Their `DictionaryInfoType` is the
//! [`DictionaryInfo`] trait.
//!
//! Differences from the C++:
//! - The C++ global `base::FeatureList` is passed as `features`, and the C++
//!   `base::Time::Now()` comes from a [`Clock`]. The HTTP header functions need
//!   a [`ResponseHeadersDeps`], so the deps are passed too.
//! - `base::expected<T, E>` is `Result<T, E>`. `scoped_refptr<SharedDictionary>`
//!   is `Option<Rc<dyn SharedDictionary>>`, and `scoped_refptr<SharedDictionaryWriter>`
//!   is `Box<dyn SharedDictionaryWriter>`.
//! - The `SharedDictionaryStorage` methods take `&self`. An implementation that
//!   changes its state keeps it behind interior mutability, as the C++ objects
//!   do.
//! - The C++ `std::map`s are `BTreeMap`s. The origin key has the same order. The
//!   `match-dest` sets compare by their elements here, not by their bits as in
//!   C++, so [`get_matching_dictionary_from_dictionary_info_map`] visits the
//!   entries of one origin in the C++ order, which decides ties.
//! - The `SchemeHostPort` of a URL is built with `url_parse_s1::Url`, the URL
//!   parser that has no IDNA support, as its `UrlFunctions`.
//! - The C++ constructor and destructor of `SharedDictionaryStorage` are the
//!   defaults, and Rust has no counterpart.
//! - The `CHECK`s are `assert!`s, and the `# Panics` notes of each function say
//!   which ones can stop the process.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::{
    FetchResponseType, RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::shared_dictionary_error::SharedDictionaryError;
use components_sync_device_info_s1::simple_url_pattern_matcher::{
    SimpleUrlPatternMatcher, UrlPatternEngine,
};
use net_device_bound_sessions_s1::shared_dictionary::SharedDictionary;
use net_device_bound_sessions_s1::shared_dictionary_isolation_key::SharedDictionaryIsolationKey;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::structured_headers::{
    parse_dictionary, BareItem, InnerList, ParameterizedItem, ParameterizedMember,
};
use services_network_s3::shared_dictionary_constants::{
    kDictionaryIdMaxLength, kOptionNameId, kOptionNameMatch, kOptionNameMatchDest, kOptionNameTTL,
    kOptionNameType,
};
use services_network_s4::request_destination::{
    EmptyRequestDestinationOption, RequestDestinationFromString, RequestDestinationSet,
};
use services_network_s4::shared_dictionary_writer::SharedDictionaryWriter;
use services_network_s6::features::COMPRESSION_DICTIONARY_TTL;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `kDefaultTypeRaw`: the type of a dictionary when `type` is not given.
const DEFAULT_TYPE_RAW: &str = "raw";

/// The fields of a `use-as-dictionary` header, `DictionaryHeaderInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DictionaryHeaderInfo {
    match_pattern: String,
    match_dest: RequestDestinationSet,
    dict_type: String,
    id: String,
    ttl: Option<TimeDelta>,
}

impl DictionaryHeaderInfo {
    /// C++ `DictionaryHeaderInfo(match, match_dest, type, id, ttl)`.
    fn new(
        match_pattern: String,
        match_dest: RequestDestinationSet,
        dict_type: String,
        id: String,
        ttl: Option<TimeDelta>,
    ) -> Self {
        Self {
            match_pattern,
            match_dest,
            dict_type,
            id,
            ttl,
        }
    }
}

/// C++ `GetIfItem`: the bare item of a member, if it is an item.
fn get_if_item(member: &ParameterizedMember) -> Option<&BareItem> {
    member
        .get_if_item()
        .map(|item: &ParameterizedItem| &item.item)
}

/// C++ `GetIfInnerList`: the items of a member, if it is an inner list.
fn get_if_inner_list(member: &ParameterizedMember) -> Option<&Vec<ParameterizedItem>> {
    member
        .get_if_inner_list()
        .map(|list: &InnerList| &list.items)
}

/// C++ `CalculateExpiration`. An explicit `ttl` overrides the expiration
/// that the HTTP caching headers give.
fn calculate_expiration<D: ResponseHeadersDeps>(
    deps: &D,
    headers: &HttpResponseHeaders,
    request_time: Time,
    response_time: Time,
    ttl: Option<TimeDelta>,
) -> TimeDelta {
    // An explicit "ttl" value overrides the calculated expiration from the HTTP
    // caching headers.
    if let Some(ttl) = ttl {
        return ttl;
    }
    // Use the freshness lifetime calculated from the response header.
    let lifetimes = headers.get_freshness_lifetimes(deps, response_time);
    // We calculate `expires_value` which is a delta from the response time to
    // the expiration time. So we get the age of the response on the response
    // time by setting `current_time` argument to `response_time`.
    let age_on_response_time =
        headers.get_current_age(deps, request_time, response_time, response_time);
    // We can use `freshness + staleness - current_age` as the expiration time.
    lifetimes.freshness + lifetimes.staleness - age_on_response_time
}

/// C++ `ParseDictionaryHeaderInfo`. Reads the members of the
/// `use-as-dictionary` header. The `ttl` member is read only when the
/// `CompressionDictionaryTTL` feature is on.
fn parse_dictionary_header_info(
    features: &FeatureList,
    use_as_dictionary_header: &[u8],
) -> Result<DictionaryHeaderInfo, SharedDictionaryError> {
    let Some(dictionary) = parse_dictionary(use_as_dictionary_header) else {
        return Err(SharedDictionaryError::kWriteErrorInvalidStructuredHeader);
    };

    let mut match_value: Option<String> = None;
    // Maybe we don't need to support multiple match-dest.
    // https://github.com/httpwg/http-extensions/issues/2722
    let mut match_dest_values = RequestDestinationSet::new();
    let mut type_value: Option<String> = None;
    let mut id_value: Option<String> = None;
    let mut ttl: Option<TimeDelta> = None;
    for (key, value) in &dictionary.members {
        let key = key.as_str();
        if key == kOptionNameMatch {
            let Some(text) = get_if_item(value).and_then(BareItem::get_if_string) else {
                return Err(SharedDictionaryError::kWriteErrorNonStringMatchField);
            };
            match_value = Some(text.to_owned());
        } else if key == kOptionNameMatchDest {
            // `match-dest` must be a list.
            let Some(inner_list) = get_if_inner_list(value) else {
                return Err(SharedDictionaryError::kWriteErrorNonListMatchDestField);
            };
            for item in inner_list {
                let Some(text) = item.item.get_if_string() else {
                    return Err(SharedDictionaryError::kWriteErrorNonStringInMatchDestList);
                };
                // We use the empty string "" for RequestDestination::kEmpty in
                // `match-dest`.
                if let Some(dest) = RequestDestinationFromString(
                    text,
                    EmptyRequestDestinationOption::UseTheEmptyString,
                ) {
                    match_dest_values.insert(dest);
                }
            }
            // A list that is entirely made up of unknown destinations will never
            // match anything.
            if !inner_list.is_empty() && match_dest_values.is_empty() {
                return Err(SharedDictionaryError::kWriteErrorInvalidMatchDestList);
            }
        } else if key == kOptionNameType {
            let Some(text) = get_if_item(value).and_then(BareItem::get_if_token) else {
                return Err(SharedDictionaryError::kWriteErrorNonTokenTypeField);
            };
            type_value = Some(text.to_owned());
        } else if key == kOptionNameId {
            let Some(text) = get_if_item(value).and_then(BareItem::get_if_string) else {
                return Err(SharedDictionaryError::kWriteErrorNonStringIdField);
            };
            // The C++ size() is the number of bytes.
            if text.len() as u64 > kDictionaryIdMaxLength {
                return Err(SharedDictionaryError::kWriteErrorTooLongIdField);
            }
            id_value = Some(text.to_owned());
        } else if key == kOptionNameTTL && features.is_enabled(&COMPRESSION_DICTIONARY_TTL) {
            let Some(ttl_seconds) = get_if_item(value).and_then(BareItem::get_if_integer) else {
                return Err(SharedDictionaryError::kWriteErrorNonIntegerTTLField);
            };
            if ttl_seconds <= 0 {
                return Err(SharedDictionaryError::kWriteErrorInvalidTTLField);
            }
            ttl = Some(TimeDelta::from_secs(ttl_seconds));
        }
    }
    let Some(match_pattern) = match_value else {
        return Err(SharedDictionaryError::kWriteErrorNoMatchField);
    };

    Ok(DictionaryHeaderInfo::new(
        match_pattern,
        match_dest_values,
        type_value.unwrap_or_else(|| DEFAULT_TYPE_RAW.to_owned()),
        id_value.unwrap_or_default(),
        ttl,
    ))
}

/// The `SchemeHostPort` of `url`, which is the key of the dictionary maps.
fn scheme_host_port_of(url: &GURL) -> SchemeHostPort {
    SchemeHostPort::from_gurl(&url_parse_s1::Url::default(), url)
}

/// The fields of a registered dictionary that the map functions read. This is
/// the `DictionaryInfoType` of the C++ templates.
pub trait DictionaryInfo<E: UrlPatternEngine> {
    /// C++ `url()`.
    fn url(&self) -> &GURL;
    /// C++ `response_time()`.
    fn response_time(&self) -> Time;
    /// C++ `expiration()`.
    fn expiration(&self) -> TimeDelta;
    /// C++ `last_fetch_time()`.
    fn last_fetch_time(&self) -> Time;
    /// C++ `id()`.
    fn id(&self) -> &str;
    /// C++ `match()`: the `match` pattern as it was written.
    fn match_pattern(&self) -> &str;
    /// C++ `match_dest()`.
    fn match_dest(&self) -> &RequestDestinationSet;
    /// C++ `matcher()`. `None` where the C++ pointer is null.
    fn matcher(&self) -> Option<&SimpleUrlPatternMatcher<E>>;
}

/// The callback of `GetDictionary`, `base::OnceCallback<void(scoped_refptr<SharedDictionary>)>`.
pub type DictionaryCallback = Box<dyn FnOnce(Option<Rc<dyn SharedDictionary>>)>;

/// The registered dictionaries of one storage: by origin, then by
/// `(match, match-dest)`. It is C++ `std::map<url::SchemeHostPort,
/// std::map<std::tuple<std::string, RequestDestinationSet>, DictionaryInfoType>>`.
pub type DictionaryInfoMap<I> =
    BTreeMap<SchemeHostPort, BTreeMap<(String, RequestDestinationSet), I>>;

/// The methods of a shared dictionary storage, C++ `SharedDictionaryStorage`.
pub trait SharedDictionaryStorage<E: UrlPatternEngine> {
    /// C++ `GetDictionarySync`. Returns the matching dictionary. If the metadata
    /// has not been read from the database, this returns `None`.
    fn get_dictionary_sync(
        &self,
        url: &GURL,
        destination: RequestDestination,
    ) -> Option<Rc<dyn SharedDictionary>>;

    /// C++ `GetDictionary`. If the metadata has already been read, `callback` is
    /// called synchronously with the matching dictionary, or `None`. Otherwise
    /// the call waits until the metadata is available.
    fn get_dictionary(
        &self,
        url: &GURL,
        destination: RequestDestination,
        callback: DictionaryCallback,
    );

    /// C++ `isolation_key()`: the isolation key of this storage.
    fn isolation_key(&self) -> &SharedDictionaryIsolationKey;

    /// C++ `CreateWriter`, called by [`maybe_create_writer`].
    #[allow(clippy::too_many_arguments)]
    fn create_writer(
        &self,
        url: &GURL,
        last_fetch_time: Time,
        response_time: Time,
        expiration: TimeDelta,
        match_pattern: &str,
        match_dest: RequestDestinationSet,
        id: &str,
        matcher: Box<SimpleUrlPatternMatcher<E>>,
    ) -> Result<Box<dyn SharedDictionaryWriter>, SharedDictionaryError>;

    /// C++ `UpdateLastFetchTimeIfAlreadyRegistered`. If the matching dictionary
    /// is already registered, this updates its `last_fetch_time` and returns
    /// true. Otherwise it returns false.
    #[allow(clippy::too_many_arguments)]
    fn update_last_fetch_time_if_already_registered(
        &self,
        url: &GURL,
        response_time: Time,
        expiration: TimeDelta,
        match_pattern: &str,
        match_dest: &RequestDestinationSet,
        id: &str,
        ttl: Option<TimeDelta>,
        last_fetch_time: Time,
    ) -> bool;
}

/// C++ `SharedDictionaryStorage::MaybeCreateWriter`. Returns a writer if
/// `headers` has a valid `use-as-dictionary` header, and
/// `access_allowed_check_callback` returns true.
///
/// `storage` is `None` when the request is not from a secure context. An
/// opaque response is not a dictionary to register.
///
/// # Panics
///
/// Panics if `response_tainting` is `FetchResponseType::kOpaque`. The C++ `CHECK_NE`
/// of that value is kept, since the caller must not pass an opaque response
/// here.
#[allow(clippy::too_many_arguments)]
pub fn maybe_create_writer<E, D>(
    deps: &D,
    engine: &E,
    features: &FeatureList,
    use_as_dictionary_header: &[u8],
    shared_dictionary_writer_enabled: bool,
    storage: Option<&dyn SharedDictionaryStorage<E>>,
    request_mode: RequestMode,
    response_tainting: FetchResponseType,
    url: &GURL,
    request_time: Time,
    response_time: Time,
    headers: &HttpResponseHeaders,
    was_fetched_via_cache: bool,
    access_allowed_check_callback: Box<dyn FnOnce() -> bool>,
) -> Result<Box<dyn SharedDictionaryWriter>, SharedDictionaryError>
where
    E: UrlPatternEngine,
    D: Clock + ResponseHeadersDeps,
{
    // Supports storing dictionaries if the request was fetched by cors enabled
    // mode request or same-origin mode request or no-cors mode same origin
    // request.
    match request_mode {
        RequestMode::kSameOrigin => {}
        RequestMode::kNoCors => {
            // Basic `response_tainting` for no-cors request means that the response
            // is from same origin without any cross origin redirect.
            if response_tainting != FetchResponseType::kBasic {
                return Err(SharedDictionaryError::kWriteErrorCossOriginNoCorsRequest);
            }
        }
        RequestMode::kCors => {}
        RequestMode::kCorsWithForcedPreflight => {}
        RequestMode::kNavigate => {}
    }
    if !shared_dictionary_writer_enabled {
        return Err(SharedDictionaryError::kWriteErrorFeatureDisabled);
    }
    // CorsURLLoader passes no storage, when the request is not from a secure
    // context.
    let Some(storage) = storage else {
        return Err(SharedDictionaryError::kWriteErrorNonSecureContext);
    };
    // Opaque response tainting requests should not trigger dictionary
    // registration.
    assert_ne!(
        FetchResponseType::kOpaque,
        response_tainting,
        "opaque responses must not reach MaybeCreateWriter"
    );

    let info = parse_dictionary_header_info(features, use_as_dictionary_header)?;

    let expiration = calculate_expiration(deps, headers, request_time, response_time, info.ttl);
    if expiration <= TimeDelta::ZERO {
        return Err(SharedDictionaryError::kWriteErrorExpiredResponse);
    }

    if info.dict_type != DEFAULT_TYPE_RAW {
        // Currently we only support `raw` type.
        return Err(SharedDictionaryError::kWriteErrorUnsupportedType);
    }
    let last_fetch_time = deps.now();
    // Do not write an existing shared dictionary from the HTTP caches to the
    // shared dictionary storage. Note that IsAlreadyRegistered() can return false
    // even when `was_fetched_via_cache` is true. This is because the shared
    // dictionary storage has its own cache eviction logic, which is different
    // from the HTTP Caches's eviction logic.
    if was_fetched_via_cache
        && storage.update_last_fetch_time_if_already_registered(
            url,
            response_time,
            expiration,
            &info.match_pattern,
            &info.match_dest,
            &info.id,
            info.ttl,
            last_fetch_time,
        )
    {
        return Err(SharedDictionaryError::kWriteErrorAlreadyRegistered);
    }

    if !access_allowed_check_callback() {
        return Err(SharedDictionaryError::kWriteErrorDisallowedBySettings);
    }

    let Ok(matcher) = SimpleUrlPatternMatcher::<E>::create(engine, &info.match_pattern, Some(url))
    else {
        return Err(SharedDictionaryError::kWriteErrorInvalidMatchField);
    };

    storage.create_writer(
        url,
        last_fetch_time,
        response_time,
        expiration,
        &info.match_pattern,
        info.match_dest,
        &info.id,
        matcher,
    )
}

/// The bits of a destination set, as C++ `base::EnumSet` compares them: the
/// destination with value `v` is bit `v`. The values are below 64.
fn destination_bits(set: &RequestDestinationSet) -> u64 {
    set.iter().fold(0u64, |bits, dest| {
        bits | 1u64.checked_shl(*dest as u32).unwrap_or(0)
    })
}

/// The entries of one origin in the order of the C++ `std::map`: by `match`,
/// then by the `match-dest` bits. The Rust `BTreeSet` order of the destinations
/// differs from it, and the order decides the tie in
/// [`get_matching_dictionary_from_dictionary_info_map`].
fn entries_in_cpp_order<I>(
    entries: &mut BTreeMap<(String, RequestDestinationSet), I>,
) -> Vec<(&(String, RequestDestinationSet), &mut I)> {
    let mut ordered: Vec<_> = entries.iter_mut().collect();
    ordered.sort_by(|(a, _), (b, _)| {
        (a.0.as_str(), destination_bits(&a.1)).cmp(&(b.0.as_str(), destination_bits(&b.1)))
    });
    ordered
}

/// C++ `GetMatchingDictionaryFromDictionaryInfoMap`. Returns the registered
/// dictionary that matches `url` and `destination`, or `None`. Dictionaries
/// that have expired are added to `expired_entries` and are not matched.
///
/// Among matching dictionaries, the one that RFC 9842 section 2.2.3 prefers
/// wins: a match with a `match-dest` first, then the longer `match`, then the
/// more recent last fetch.
///
/// # Panics
///
/// Panics where the C++ `CHECK`s fail: a stored key that differs from its
/// dictionary's `match` and `match-dest`, or a dictionary without a matcher.
pub fn get_matching_dictionary_from_dictionary_info_map<'a, E, I, C>(
    clock: &C,
    engine: &E,
    dictionary_info_map: &'a mut DictionaryInfoMap<I>,
    url: &GURL,
    destination: RequestDestination,
    expired_entries: &mut Vec<&'a mut I>,
) -> Option<&'a mut I>
where
    E: UrlPatternEngine,
    I: DictionaryInfo<E>,
    C: Clock + ?Sized,
{
    let entries = dictionary_info_map.get_mut(&scheme_host_port_of(url))?;
    let now = clock.now();
    let mut matched_info: Option<&'a mut I> = None;
    for (key, info) in entries_in_cpp_order(entries) {
        assert!(
            key.0 == info.match_pattern() && key.1 == *info.match_dest(),
            "the key of a dictionary must match its match and match-dest"
        );

        // Keep track of (but don't match) expired entries.
        if info.response_time() + info.expiration() <= now {
            expired_entries.push(info);
            continue;
        }

        // When `match_dest` is empty, we don't check the `destination`.
        if !info.match_dest().is_empty() && !info.match_dest().contains(&destination) {
            continue;
        }
        let Some(matcher) = info.matcher() else {
            panic!("a registered dictionary must have a matcher");
        };
        if !matcher.match_url(engine, url) {
            continue;
        }

        if let Some(current) = matched_info.as_deref() {
            // Prioritize matching dictionaries according to the rules in
            // Section 2.2.3 of RFC 9842:
            // https://www.rfc-editor.org/rfc/rfc9842.html#section-2.2.3
            let current_has_dest = !current.match_dest().is_empty();
            let info_has_dest = !info.match_dest().is_empty();
            let info_is_better = if current_has_dest != info_has_dest {
                // 1. A dictionary that specifies and matches a "match-dest" takes
                //    precedence over a match that does not use a destination.
                info_has_dest
            } else if current.match_pattern().len() != info.match_pattern().len() {
                // 2. Given equivalent destination precedence, a dictionary with a
                //    longer (more specific) "match" path takes precedence.
                info.match_pattern().len() > current.match_pattern().len()
            } else {
                // 3. Given equivalent destination and match length precedence, the
                //    dictionary with the most recent last-fetch time takes precedence.
                info.last_fetch_time() >= current.last_fetch_time()
            };
            if !info_is_better {
                continue;
            }
        }
        matched_info = Some(info);
    }
    matched_info
}

/// C++ `FindRegisteredInDictionaryInfoMap`. Returns the registered dictionary
/// with the same URL, `match`, `match-dest`, expiration and id, or `None`. The
/// `response_time` must be the same too, unless `ttl` is set: the response time
/// of a `ttl` dictionary changes on every fetch.
#[allow(clippy::too_many_arguments)]
pub fn find_registered_in_dictionary_info_map<'a, E, I>(
    dictionary_info_map: &'a mut DictionaryInfoMap<I>,
    url: &GURL,
    response_time: Time,
    expiration: TimeDelta,
    match_pattern: &str,
    match_dest: &RequestDestinationSet,
    id: &str,
    ttl: Option<TimeDelta>,
) -> Option<&'a mut I>
where
    E: UrlPatternEngine,
    I: DictionaryInfo<E>,
{
    let entries = dictionary_info_map.get_mut(&scheme_host_port_of(url))?;
    let info = entries.get_mut(&(match_pattern.to_owned(), match_dest.clone()))?;
    // The response_time can update on every fetch if "ttl" is used so only
    // check for the exact match of response_time if a ttl isn't present.
    if info.url() == url
        && (ttl.is_some() || info.response_time() == response_time)
        && info.expiration() == expiration
        && info.id() == id
    {
        Some(info)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
