// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/affiliation_utils.h` and
//! `.cc`.
//!
//! Strings from outside are kept as bytes (`&[u8]` and `Vec<u8>`), since the
//! C++ `std::string` may hold any bytes. The URL parser, the IDNA support and
//! the public suffix list are passed in as a [`UrlEnv`].
//!
//! The C++ `DCHECK`s are `debug_assert!`s. `CHECK` in
//! `FacetURI::GetAndroidPackageDisplayName` is an `assert!`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{Hash, Hasher};

use chromium_base::escape::{unescape_binary_url_component, unescape_rule};
use chromium_base::time::Time;
use net_base_s1::registry_controlled_domain::PrivateRegistryFilter;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_4::url_constants::HTTPS_SCHEME;
use url_parse_s1::url_parse::parse_standard_url;
use url_s1::parsed::Parsed;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon_etc::canonicalize_scheme;
use url_s2::gurl::GURL;
use url_s2::url_canon_stdstring::StdStringCanonOutput;
use url_s3::url_canon_stdurl::canonicalize_standard_url;

use crate::url_env::UrlEnv;

/// The scheme used for identifying Android applications.
const ANDROID_APP_SCHEME: &[u8] = b"android";

/// The C++ set of public suffix extensions, as the bytes of each entry.
pub type PslExtensions = BTreeSet<Vec<u8>>;

/// Returns the part of `uri` that `component` covers, or the empty slice if
/// there is no such component.
fn component_string<'u>(uri: &'u [u8], component: &Component) -> &'u [u8] {
    component.as_view_on(uri).unwrap_or(&[])
}

/// Returns true if `input` holds nothing but ASCII letters and digits, and the
/// bytes of `other_characters`.
fn contains_only_alphanumeric_and(input: &[u8], other_characters: &[u8]) -> bool {
    input
        .iter()
        .all(|&c| c.is_ascii_alphabetic() || c.is_ascii_digit() || other_characters.contains(&c))
}

/// Canonicalizes a Web facet URI into `canonical_uri`, and returns true if
/// canonicalization was successful and produced a valid URI.
fn canonicalize_web_facet_uri(
    env: &UrlEnv,
    input_uri: &[u8],
    input_parsed: &Parsed,
    canonical_uri: &mut Vec<u8>,
) -> bool {
    let mut canonical_parsed = Parsed::default();
    let canonicalization_succeeded;
    {
        let mut canonical_output = StdStringCanonOutput::new(canonical_uri);
        canonicalization_succeeded = canonicalize_standard_url(
            env.idna(),
            &env.url(),
            input_uri,
            input_parsed,
            SchemeType::WithHostPortAndUserInformation,
            None,
            &mut canonical_output,
            &mut canonical_parsed,
        );
        canonical_output.complete();
    }

    if canonicalization_succeeded
        && canonical_parsed.host.is_nonempty()
        && !canonical_parsed.username.is_valid()
        && !canonical_parsed.password.is_valid()
        && component_string(canonical_uri, &canonical_parsed.path) == b"/"
        && !canonical_parsed.query.is_valid()
        && !canonical_parsed.r#ref.is_valid()
    {
        // Get rid of the trailing slash added by CanonicalizeStandardURL().
        let path_begin = usize::try_from(canonical_parsed.path.begin).unwrap_or(usize::MAX);
        let path_len = usize::try_from(canonical_parsed.path.len).unwrap_or(usize::MAX);
        debug_assert_eq!(path_begin, canonical_uri.len().wrapping_sub(1));
        if let Some(end) = path_begin.checked_add(path_len) {
            if end <= canonical_uri.len() {
                canonical_uri.drain(path_begin..end);
            }
        }
        return true;
    }
    false
}

/// Adds padding until the length of the base64-encoded `data` becomes a
/// multiple of 4, and returns true if the thusly obtained `data` is now
/// correctly padded, i.e., there are at most 2 padding characters (`=`) at the
/// very end.
fn canonicalize_base64_padding(data: &mut Vec<u8>) -> bool {
    while !data.len().is_multiple_of(4) {
        data.push(b'=');
    }

    match data.iter().position(|&c| c == b'=') {
        None => true,
        Some(first_padding) => {
            data.len() - first_padding <= 2 && data[first_padding..].iter().all(|&c| c == b'=')
        }
    }
}

/// Canonicalizes the username component in an Android facet URI (containing the
/// certificate hash), and returns true if canonicalization was successful and
/// produced a valid non-empty component.
fn canonicalize_hash_component(input_hash: &[u8], canonical_output: &mut CanonOutput) -> bool {
    // Characters other than alphanumeric that are used in the "URL and filename
    // safe" base64 alphabet; plus the padding ('=').
    const BASE64_NON_ALPHANUMERIC_CHARS: &[u8] = b"-_=";

    let mut base64_encoded_hash = unescape_binary_url_component(input_hash, unescape_rule::NORMAL);

    if !base64_encoded_hash.is_empty()
        && canonicalize_base64_padding(&mut base64_encoded_hash)
        && contains_only_alphanumeric_and(&base64_encoded_hash, BASE64_NON_ALPHANUMERIC_CHARS)
    {
        canonical_output.append(&base64_encoded_hash);
        canonical_output.push_back(b'@');
        return true;
    }
    false
}

/// Canonicalizes the host component in an Android facet URI (containing the
/// package name), and returns true if canonicalization was successful and
/// produced a valid non-empty component.
fn canonicalize_package_name_component(
    input_package_name: &[u8],
    canonical_output: &mut CanonOutput,
) -> bool {
    // Characters other than alphanumeric that are permitted in the package
    // names.
    const PACKAGE_NAME_NON_ALPHANUMERIC_CHARS: &[u8] = b"._";

    let package_name = unescape_binary_url_component(input_package_name, unescape_rule::NORMAL);

    // The C++ code notes that a regular expression could check this more
    // thoroughly. The character check is what the C++ does.
    if !package_name.is_empty()
        && contains_only_alphanumeric_and(&package_name, PACKAGE_NAME_NON_ALPHANUMERIC_CHARS)
    {
        canonical_output.append(&package_name);
        return true;
    }
    false
}

/// Canonicalizes an Android facet URI into `canonical_output`, and returns true
/// if canonicalization was successful and produced a valid URI.
fn canonicalize_android_facet_uri(
    input_uri: &[u8],
    input_parsed: &Parsed,
    canonical_output: &mut CanonOutput,
) -> bool {
    let mut unused = Component::default();
    let mut success = canonicalize_scheme(
        Some(component_string(input_uri, &input_parsed.scheme)),
        canonical_output,
        &mut unused,
    );

    canonical_output.push_back(b'/');
    canonical_output.push_back(b'/');

    // We cannot use url::CanonicalizeUserInfo as that would percent encode the
    // base64 padding characters ('=').
    success &= canonicalize_hash_component(
        component_string(input_uri, &input_parsed.username),
        canonical_output,
    );

    // We cannot use url::CanonicalizeHost as that would convert the package
    // name to lower case, but the package name is case sensitive.
    success &= canonicalize_package_name_component(
        component_string(input_uri, &input_parsed.host),
        canonical_output,
    );

    success
        && input_parsed.password.is_empty()
        && (input_parsed.path.is_empty() || component_string(input_uri, &input_parsed.path) == b"/")
        && input_parsed.port.is_empty()
        && !input_parsed.query.is_valid()
        && !input_parsed.r#ref.is_valid()
}

/// Computes the canonicalized form of `input_uri` into `canonical_uri`, and
/// returns true if canonicalization was successful and produced a valid URI.
/// If it fails, `canonical_uri` is the input.
fn parse_and_canonicalize_facet_uri(
    env: &UrlEnv,
    input_uri: &[u8],
    canonical_uri: &mut Vec<u8>,
) -> bool {
    canonical_uri.clear();

    let input_parsed = parse_standard_url(input_uri);
    let scheme = component_string(input_uri, &input_parsed.scheme);
    if scheme.eq_ignore_ascii_case(HTTPS_SCHEME.as_bytes()) {
        return canonicalize_web_facet_uri(env, input_uri, &input_parsed, canonical_uri);
    }
    if scheme.eq_ignore_ascii_case(ANDROID_APP_SCHEME) {
        let mut canonical_output = CanonOutput::new();
        let succeeded =
            canonicalize_android_facet_uri(input_uri, &input_parsed, &mut canonical_output);
        canonical_uri.extend_from_slice(canonical_output.view());
        return succeeded;
    }

    canonical_uri.clear();
    canonical_uri.extend_from_slice(input_uri);
    false
}

/// Extracts and sorts the facet URIs of the given affiliated facets. This is
/// used to determine whether two equivalence classes are equal.
fn extract_and_sort_facet_uris(facets: &[Facet]) -> Vec<FacetUri> {
    let mut uris: Vec<FacetUri> = facets.iter().map(|facet| facet.uri.clone()).collect();
    uris.sort();
    uris
}

/// Appends a new level to `main_domain` from `full_domain`. `main_domain` must
/// be a suffix of `full_domain`. Returns false, and leaves `main_domain`
/// alone, if that does not hold.
fn increase_domain_level(full_domain: &[u8], main_domain: &mut Vec<u8>) -> bool {
    let full_len = full_domain.len();
    let main_len = main_domain.len();
    if full_len <= main_len {
        return false;
    }
    // The label separator before `main_domain`.
    let dot = full_len - main_len - 1;
    if full_domain.get(dot) != Some(&b'.') {
        return false;
    }
    // Find the next '.' to the left of it.
    let start = full_domain[..dot]
        .iter()
        .rposition(|&c| c == b'.')
        .map_or(0, |position| position + 1);
    *main_domain = full_domain[start..].to_vec();
    true
}

/// An implementation of the disjoint-set data structure
/// (https://en.wikipedia.org/wiki/Disjoint-set_data_structure). This
/// implementation uses the path compression and union by rank optimizations,
/// achieving near-constant runtime on all operations.
///
/// Each element starts in its own set. [`DisjointSet::merge_sets`] merges the
/// sets of two elements.
struct DisjointSet {
    /// The parent of the element at each index.
    parent_id: Vec<usize>,
    /// The upper bound of the depth of the tree of each root.
    ranks: Vec<usize>,
}

impl DisjointSet {
    fn new(size: usize) -> Self {
        Self {
            parent_id: (0..size).collect(),
            ranks: vec![0; size],
        }
    }

    /// Merges the sets of `set1` and `set2`. The set with the higher rank
    /// becomes the parent of the other.
    fn merge_sets(&mut self, set1: usize, set2: usize) {
        let set1 = self.get_root(set1);
        let set2 = self.get_root(set2);
        if set1 == set2 {
            return;
        }

        // Update the parent based on the rank.
        if self.ranks[set1] > self.ranks[set2] {
            self.parent_id[set2] = set1;
        } else {
            self.parent_id[set1] = set2;
            // If the ranks were equal, the rank of the new root goes up by one.
            if self.ranks[set1] == self.ranks[set2] {
                self.ranks[set2] += 1;
            }
        }
    }

    /// Returns the disjoint sets after merging. Every element is in one of
    /// them. The sets are in the order of their roots.
    fn get_disjoint_sets(&mut self) -> Vec<Vec<usize>> {
        let mut disjoint_sets: Vec<Vec<usize>> = vec![Vec::new(); self.parent_id.len()];
        for i in 0..self.parent_id.len() {
            // Append all elements to the root.
            let root = self.get_root(i);
            disjoint_sets[root].push(i);
        }
        // Clear the empty sets.
        disjoint_sets.retain(|set| !set.is_empty());
        disjoint_sets
    }

    /// Returns the root of `index`, and points the elements on the way to it
    /// at the root.
    fn get_root(&mut self, index: usize) -> usize {
        let mut root = index;
        while self.parent_id[root] != root {
            root = self.parent_id[root];
        }
        // To speed up future lookups, flatten the tree along the way.
        let mut current = index;
        while self.parent_id[current] != root {
            let next = self.parent_id[current];
            self.parent_id[current] = root;
            current = next;
        }
        root
    }
}

/// A facet URI. The canonical spec is the form that is compared and stored.
/// Two facet URIs are equal and ordered by their canonical spec alone.
#[derive(Clone, Debug, Default)]
pub struct FacetUri {
    is_valid: bool,
    canonical_spec: Vec<u8>,
    parsed: Parsed,
}

impl FacetUri {
    /// Parses and canonicalizes `spec`. The result is valid only if the
    /// canonicalization succeeds.
    pub fn from_potentially_invalid_spec(env: &UrlEnv, spec: &[u8]) -> Self {
        let mut canonical_spec = Vec::new();
        let is_valid = parse_and_canonicalize_facet_uri(env, spec, &mut canonical_spec);
        Self::with_spec(canonical_spec, is_valid)
    }

    /// Makes a facet URI from a spec that is already canonical.
    pub fn from_canonical_spec(canonical_spec: &[u8]) -> Self {
        Self::with_spec(canonical_spec.to_vec(), true)
    }

    fn with_spec(canonical_spec: Vec<u8>, is_valid: bool) -> Self {
        let parsed = parse_standard_url(&canonical_spec);
        Self {
            is_valid,
            canonical_spec,
            parsed,
        }
    }

    /// Returns true if this is a web facet URI, with the `https` scheme.
    pub fn is_valid_web_facet_uri(&self) -> bool {
        self.scheme() == HTTPS_SCHEME.as_bytes()
    }

    /// Returns true if this is an Android facet URI, with the `android` scheme.
    pub fn is_valid_android_facet_uri(&self) -> bool {
        self.scheme() == ANDROID_APP_SCHEME
    }

    /// Returns the package name in reverse order of its labels, joined with
    /// dots, for display. The name must be an Android facet URI.
    ///
    /// # Panics
    ///
    /// Panics if this is not an Android facet URI (C++ `CHECK`).
    pub fn get_android_package_display_name(&self) -> Vec<u8> {
        assert!(
            self.is_valid_android_facet_uri(),
            "GetAndroidPackageDisplayName needs an Android facet URI"
        );
        // Whitespace is trimmed with the ASCII whitespace characters.
        let mut parts: Vec<&[u8]> = self
            .android_package_name()
            .split(|&c| c == b'.')
            .map(|part| part.trim_ascii())
            .collect();
        parts.reverse();
        parts.join(&b'.')
    }

    /// Returns true if this is a valid facet URI.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// Returns true if there is no spec.
    pub fn is_empty(&self) -> bool {
        self.canonical_spec.is_empty()
    }

    /// Returns the scheme, or the empty slice if this is not valid.
    pub fn scheme(&self) -> &[u8] {
        if self.is_valid() {
            component_string(&self.canonical_spec, &self.parsed.scheme)
        } else {
            &[]
        }
    }

    /// Returns the package name of an Android facet URI, or the empty slice.
    pub fn android_package_name(&self) -> &[u8] {
        if !self.is_valid_android_facet_uri() {
            return &[];
        }
        component_string(&self.canonical_spec, &self.parsed.host)
    }

    /// Returns the canonical spec. Only valid facet URIs have one.
    pub fn canonical_spec(&self) -> &[u8] {
        debug_assert!(self.is_valid);
        &self.canonical_spec
    }

    /// Returns the spec, which may be invalid.
    pub fn potentially_invalid_spec(&self) -> &[u8] {
        &self.canonical_spec
    }
}

impl PartialEq for FacetUri {
    fn eq(&self, other: &Self) -> bool {
        self.canonical_spec == other.canonical_spec
    }
}

impl Eq for FacetUri {}

impl PartialOrd for FacetUri {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FacetUri {
    fn cmp(&self, other: &Self) -> Ordering {
        self.canonical_spec.cmp(&other.canonical_spec)
    }
}

impl Hash for FacetUri {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.canonical_spec.hash(state);
    }
}

impl fmt::Display for FacetUri {
    /// `operator<<`. The spec is written as UTF-8, so bytes that are not UTF-8
    /// are written as U+FFFD.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(self.potentially_invalid_spec()))
    }
}

/// `FacetURIHash`: hashes the spec of a facet URI.
#[derive(Clone, Copy, Debug, Default)]
pub struct FacetUriHash;

impl FacetUriHash {
    /// Returns the hash of the spec. The value differs from the C++ one, which
    /// is `std::hash<std::string>`.
    pub fn hash_value(&self, facet_uri: &FacetUri) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        facet_uri.potentially_invalid_spec().hash(&mut hasher);
        hasher.finish()
    }
}

/// Branding information of a facet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FacetBrandingInfo {
    /// The name to display.
    pub name: String,
    /// The URL of the icon.
    pub icon_url: GURL,
}

/// A pattern of URLs with the address of the page that changes a password.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangePasswordPattern {
    /// The regular expression, in RE2 syntax.
    pub url_pattern_re2: String,
    /// The URL to change the password at.
    pub change_password_url: GURL,
}

/// A facet, which is an app or a web site of an affiliated group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facet {
    /// The URI of the facet.
    pub uri: FacetUri,
    /// The branding of the facet.
    pub branding_info: FacetBrandingInfo,
    /// The URL to change the password at.
    pub change_password_url: GURL,
    /// The patterns of URLs of change password pages.
    pub change_password_patterns: Vec<ChangePasswordPattern>,
    /// The main domain of the facet, as bytes. Empty if not known.
    pub main_domain: Vec<u8>,
    /// Whether the facet is synthesized and not in the data.
    pub is_facet_synthesized: bool,
}

impl Facet {
    /// `Facet::Facet`. The other fields are their defaults.
    pub fn new(
        uri: FacetUri,
        branding_info: FacetBrandingInfo,
        change_password_url: GURL,
        main_domain: Vec<u8>,
    ) -> Self {
        Self {
            uri,
            branding_info,
            change_password_url,
            change_password_patterns: Vec::new(),
            main_domain,
            is_facet_synthesized: false,
        }
    }
}

/// A list of facets.
pub type AffiliatedFacets = Vec<Facet>;

/// A group of facets, with the branding of the group.
#[derive(Clone, Debug, Default)]
pub struct GroupedFacets {
    /// The facets of the group.
    pub facets: Vec<Facet>,
    /// The branding of the group.
    pub branding_info: FacetBrandingInfo,
}

impl PartialEq for GroupedFacets {
    /// `operator==(const GroupedFacets&, const GroupedFacets&)`: the facets are
    /// the same as a multiset, and the branding is the same.
    fn eq(&self, other: &Self) -> bool {
        if self.facets.len() != other.facets.len() {
            return false;
        }
        let mut unmatched: Vec<&Facet> = other.facets.iter().collect();
        for facet in &self.facets {
            match unmatched.iter().position(|candidate| *candidate == facet) {
                Some(position) => {
                    unmatched.swap_remove(position);
                }
                None => return false,
            }
        }
        self.branding_info == other.branding_info
    }
}

/// Merges the groups that share a main domain. The facets of a group are
/// added to the group of the other facets that have the same main domain.
pub fn merge_related_groups(
    env: &UrlEnv,
    psl_extensions: &PslExtensions,
    groups: &[GroupedFacets],
) -> Vec<GroupedFacets> {
    let mut unions = DisjointSet::new(groups.len());
    let mut main_domain_to_group: BTreeMap<Vec<u8>, usize> = BTreeMap::new();

    for (i, group) in groups.iter().enumerate() {
        for facet in &group.facets {
            if facet.uri.is_valid_android_facet_uri() {
                continue;
            }

            // If the domain is empty, compute it.
            let main_domain = if facet.main_domain.is_empty() {
                get_extended_top_level_domain(
                    env,
                    &env.gurl(facet.uri.potentially_invalid_spec()),
                    psl_extensions,
                )
            } else {
                facet.main_domain.clone()
            };

            if main_domain.is_empty() {
                continue;
            }

            match main_domain_to_group.get(&main_domain) {
                None => {
                    main_domain_to_group.insert(main_domain, i);
                }
                Some(&existing) => unions.merge_sets(i, existing),
            }
        }
    }

    let mut result = Vec::new();
    for merged_groups in unions.get_disjoint_sets() {
        let mut group = GroupedFacets::default();
        for group_id in merged_groups {
            // Move all the elements into a new vector.
            group.facets.extend(groups[group_id].facets.iter().cloned());
            // Use the non-empty branding for a combined group.
            if !groups[group_id].branding_info.icon_url.is_empty() {
                group.branding_info = groups[group_id].branding_info.clone();
            }
        }
        result.push(group);
    }
    result
}

/// The facets of an equivalence class, and when they were last updated.
#[derive(Clone, Debug, Default)]
pub struct AffiliatedFacetsWithUpdateTime {
    /// The facets.
    pub facets: AffiliatedFacets,
    /// When the facets were last updated.
    pub last_update_time: Time,
}

/// Returns true if the two lists of facets hold the same facet URIs, in any
/// order.
pub fn are_equivalence_classes_equal(a: &AffiliatedFacets, b: &AffiliatedFacets) -> bool {
    a.len() == b.len() && extract_and_sort_facet_uris(a) == extract_and_sort_facet_uris(b)
}

/// Returns true if `uri` is a valid Android facet URI.
pub fn is_valid_android_facet_uri(env: &UrlEnv, uri: &[u8]) -> bool {
    FacetUri::from_potentially_invalid_spec(env, uri).is_valid_android_facet_uri()
}

/// Returns the top-level domain of `url`, extended by the levels of
/// `psl_extensions` that are above it. Returns the empty string if there is no
/// domain.
pub fn get_extended_top_level_domain(
    env: &UrlEnv,
    url: &GURL,
    psl_extensions: &PslExtensions,
) -> Vec<u8> {
    let mut main_domain = env
        .domain_and_registry(url, PrivateRegistryFilter::IncludePrivateRegistries)
        .into_bytes();

    if main_domain.is_empty() {
        return main_domain;
    }

    let full_domain = url.host().to_vec();

    // Something went wrong, and it should not happen. Return early.
    if !full_domain.ends_with(&main_domain) {
        return main_domain;
    }

    // If a domain is contained within the PSL extension list, an additional
    // subdomain is added to that domain. This is done until the domain is not
    // contained within the PSL extension list or fully shown. For multi-level
    // extensions, this only works if all sublevels are in the PSL extension
    // list.
    while main_domain != full_domain && psl_extensions.contains(main_domain.as_slice()) {
        if !increase_domain_level(&full_domain, &mut main_domain) {
            break;
        }
    }
    main_domain
}

/// Returns true if `url1` and `url2` have the same extended top-level domain.
pub fn is_extended_public_suffix_domain_match(
    env: &UrlEnv,
    url1: &GURL,
    url2: &GURL,
    psl_extensions: &PslExtensions,
) -> bool {
    if !url1.is_valid() || !url2.is_valid() {
        return false;
    }

    let domain1 = get_extended_top_level_domain(env, url1, psl_extensions);
    let domain2 = get_extended_top_level_domain(env, url2, psl_extensions);
    if domain1.is_empty() || domain2.is_empty() {
        return false;
    }

    domain1 == domain2
}
