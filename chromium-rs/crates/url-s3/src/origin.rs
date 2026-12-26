// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The origin of a URL: `url/origin.cc` and `url/origin.h`.
//!
//! An origin is either a tuple (scheme, host, port) or an opaque origin, which
//! has a nonce and may have a precursor tuple. Functions that read a URL take
//! the `deps` argument, which parses it, as [`url_s2::gurl::GURL`] does.
//!
//! Not ported: the `PassKey` of `CreateWithNonce`, since Rust has no friend
//! classes, and the Android JNI conversions, which exist only for Android.

use std::cell::Cell;
use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;
use std::hash::Hasher;

use chromium_base::strings::base64_decode;
use chromium_base::strings::base64_encode;
use chromium_base::token::SystemRandom;
use chromium_base::token::UnguessableToken;
use third_party_api::icu::Idna;
use url_s2::gurl::TracedValue;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::pickle::PickleIterator;
use crate::pickle::PickleWriter;
use crate::scheme_host_port::ConstructPolicy;
use crate::scheme_host_port::SchemeHostPort;

/// An IDNA implementation for the constructions that never check the host.
/// They are given `ConstructPolicy::AlreadyCanonicalized`, which never calls
/// IDNA.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `Origin::Nonce`: the token that makes an opaque origin unique. The token is
/// made when it is first needed, so a nonce may have none yet.
#[derive(Debug)]
pub struct Nonce {
    token: Cell<Option<UnguessableToken>>,
}

impl Nonce {
    /// `Nonce()`: a nonce with no token yet.
    pub fn new() -> Self {
        Self {
            token: Cell::new(None),
        }
    }

    /// `Nonce(const UnguessableToken& token)`.
    pub fn from_token(token: UnguessableToken) -> Self {
        Self {
            token: Cell::new(Some(token)),
        }
    }

    /// `token()`: the token, made now if there is none.
    pub fn token(&self) -> UnguessableToken {
        match self.token.get() {
            Some(token) => token,
            None => {
                let token = UnguessableToken::create(&SystemRandom);
                self.token.set(Some(token));
                token
            }
        }
    }

    /// `raw_token()`: the token, or `None` if it has not been made yet.
    pub fn raw_token(&self) -> Option<UnguessableToken> {
        self.token.get()
    }
}

impl Default for Nonce {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for Nonce {
    /// The copy has a token, and so does the original, as in C++.
    fn clone(&self) -> Self {
        Self::from_token(self.token())
    }
}

impl PartialEq for Nonce {
    /// Two nonces without a token are equal only if they are the same value.
    fn eq(&self, other: &Self) -> bool {
        match (self.token.get(), other.token.get()) {
            (None, None) => std::ptr::eq(self, other),
            (left, right) => left == right,
        }
    }
}

impl Eq for Nonce {}

impl PartialOrd for Nonce {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Nonce {
    fn cmp(&self, other: &Self) -> Ordering {
        self.token().cmp(&other.token())
    }
}

impl Hash for Nonce {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.token().hash(state);
    }
}

impl fmt::Display for Nonce {
    /// `operator<<` for a nonce.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.raw_token() {
            None => write!(f, "(nonce TBD)"),
            Some(token) => write!(f, "{token}"),
        }
    }
}

/// `url::Origin`: a tuple origin, or an opaque origin.
///
/// The default origin is opaque, with an empty nonce, as in C++.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin {
    // `tuple` comes first, as in C++, so that it controls the sort order.
    tuple: SchemeHostPort,
    nonce: Option<Nonce>,
}

impl Default for Origin {
    /// `Origin()`: an opaque origin with an empty nonce.
    fn default() -> Self {
        Self::new()
    }
}

impl Origin {
    /// `Origin()`: an opaque origin with an empty nonce.
    pub fn new() -> Self {
        Self {
            tuple: SchemeHostPort::default(),
            nonce: Some(Nonce::new()),
        }
    }

    /// `Origin(SchemeHostPort tuple)`: a tuple origin. The tuple must be valid,
    /// which the C++ `CHECK` requires. Callers in this crate pass valid tuples.
    fn from_tuple(tuple: SchemeHostPort) -> Self {
        Self { tuple, nonce: None }
    }

    /// `Origin(const Nonce& nonce, SchemeHostPort precursor)`: an opaque origin
    /// with a precursor tuple.
    fn from_nonce_and_tuple(nonce: Nonce, precursor: SchemeHostPort) -> Self {
        Self {
            tuple: precursor,
            nonce: Some(nonce),
        }
    }

    /// `Origin::Create`: the origin of a URL. A URL with no origin gives an
    /// opaque origin.
    pub fn create<D: UrlFunctions>(deps: &D, url: &GURL) -> Self {
        if !url.is_valid() {
            return Self::new();
        }

        let tuple = if url.scheme_is_file_system() {
            // A filesystem URL's origin is that of its inner URL.
            match url.inner_url() {
                Some(inner) => SchemeHostPort::from_gurl(deps, inner),
                None => SchemeHostPort::default(),
            }
        } else if url.scheme_is_blob() {
            // A blob URL's origin is that of the URL it holds.
            let inner = GURL::from_bytes(deps, url.get_content_piece(deps));
            SchemeHostPort::from_gurl(deps, &inner)
        } else {
            SchemeHostPort::from_gurl(deps, url)
        };

        if !tuple.is_valid() {
            return Self::new();
        }
        Self::from_tuple(tuple)
    }

    /// `Origin::Resolve`: the origin of `url`, when it is loaded from an origin
    /// `base_origin`. `about:` and empty URLs keep the base origin.
    pub fn resolve<D: UrlFunctions>(deps: &D, url: &GURL, base_origin: &Origin) -> Self {
        if url.scheme_is(b"about") || url.is_empty() {
            return base_origin.clone();
        }

        let result = Self::create(deps, url);
        if !result.opaque() {
            return result;
        }
        base_origin.derive_new_opaque_origin()
    }

    /// `Origin::CreateWithNonce`: an opaque origin with a given token and a
    /// precursor tuple.
    pub fn create_with_nonce(token: UnguessableToken, tuple: SchemeHostPort) -> Self {
        Self::from_nonce_and_tuple(Nonce::from_token(token), tuple)
    }

    /// `UnsafelyCreateTupleOriginWithoutNormalization`: a tuple origin from
    /// parts that must already be canonical. `None` if they are not.
    pub fn unsafely_create_tuple_origin_without_normalization(
        idna: &dyn Idna,
        scheme: &[u8],
        host: &[u8],
        port: u16,
    ) -> Option<Self> {
        let tuple = SchemeHostPort::new_with_policy(
            idna,
            scheme.to_vec(),
            host.to_vec(),
            port,
            ConstructPolicy::CheckCanonicalization,
        );
        if !tuple.is_valid() {
            return None;
        }
        Some(Self::from_tuple(tuple))
    }

    /// `UnsafelyCreateOpaqueOriginWithoutNormalization`: an opaque origin with a
    /// precursor tuple that must be canonical. An empty precursor is allowed.
    pub fn unsafely_create_opaque_origin_without_normalization(
        idna: &dyn Idna,
        precursor_scheme: &[u8],
        precursor_host: &[u8],
        precursor_port: u16,
        nonce: Nonce,
    ) -> Option<Self> {
        let precursor = SchemeHostPort::new_with_policy(
            idna,
            precursor_scheme.to_vec(),
            precursor_host.to_vec(),
            precursor_port,
            ConstructPolicy::CheckCanonicalization,
        );
        if !precursor.is_valid()
            && !(precursor_scheme.is_empty() && precursor_host.is_empty() && precursor_port == 0)
        {
            return None;
        }
        Some(Self::from_nonce_and_tuple(nonce, precursor))
    }

    /// `CreateFromNormalizedTuple`: a tuple origin from parts that are already
    /// canonical. An invalid tuple gives the default origin.
    pub fn create_from_normalized_tuple(scheme: Vec<u8>, host: Vec<u8>, port: u16) -> Self {
        // The parts are trusted, so the host is not checked again.
        let tuple = SchemeHostPort::new_with_policy(
            &NoIdna,
            scheme,
            host,
            port,
            ConstructPolicy::AlreadyCanonicalized,
        );
        if !tuple.is_valid() {
            return Self::new();
        }
        Self::from_tuple(tuple)
    }

    /// `CreateOpaqueFromNormalizedPrecursorTuple`: an opaque origin whose
    /// precursor is already canonical.
    pub fn create_opaque_from_normalized_precursor_tuple(
        precursor_scheme: Vec<u8>,
        precursor_host: Vec<u8>,
        precursor_port: u16,
        nonce: Nonce,
    ) -> Self {
        let precursor = SchemeHostPort::new_with_policy(
            &NoIdna,
            precursor_scheme,
            precursor_host,
            precursor_port,
            ConstructPolicy::AlreadyCanonicalized,
        );
        Self::from_nonce_and_tuple(nonce, precursor)
    }

    /// The scheme, or the empty string for an opaque origin.
    pub fn scheme(&self) -> &[u8] {
        if self.opaque() {
            &[]
        } else {
            self.tuple.scheme()
        }
    }

    /// The host, or the empty string for an opaque origin.
    pub fn host(&self) -> &[u8] {
        if self.opaque() {
            &[]
        } else {
            self.tuple.host()
        }
    }

    /// The port, or 0 for an opaque origin.
    pub fn port(&self) -> u16 {
        if self.opaque() {
            0
        } else {
            self.tuple.port()
        }
    }

    /// True for an opaque origin, which has a nonce.
    pub fn opaque(&self) -> bool {
        self.nonce.is_some()
    }

    /// `Serialize`: `null` for an opaque origin, and `file://` for a file
    /// origin, as in RFC 6454. Otherwise the tuple's serialization.
    pub fn serialize(&self) -> Vec<u8> {
        if self.opaque() {
            return b"null".to_vec();
        }
        if self.scheme() == b"file" {
            return b"file://".to_vec();
        }
        self.tuple.serialize()
    }

    /// `GetURL`: a URL for the origin. An opaque origin gives an invalid URL.
    pub fn get_url<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if self.opaque() {
            return GURL::default();
        }
        if self.scheme() == b"file" {
            return GURL::from_bytes(deps, b"file:///");
        }
        self.tuple.get_url(deps)
    }

    /// `GetNonceForSerialization`: the token, made if needed.
    fn get_nonce_for_serialization(&self) -> Option<UnguessableToken> {
        self.nonce.as_ref().map(Nonce::token)
    }

    /// `IsSameOriginWith(const Origin& other)`.
    pub fn is_same_origin_with(&self, other: &Origin) -> bool {
        self == other
    }

    /// `IsSameOriginWith(const GURL& url)`: an opaque origin is never the same
    /// as a URL's origin.
    pub fn is_same_origin_with_url<D: UrlFunctions>(&self, deps: &D, url: &GURL) -> bool {
        if self.opaque() {
            return false;
        }
        self.is_same_origin_with(&Origin::create(deps, url))
    }

    /// `CanBeDerivedFrom`: whether this origin may be the origin of `url`.
    pub fn can_be_derived_from<D: UrlFunctions>(&self, deps: &D, url: &GURL) -> bool {
        debug_assert!(url.is_valid());
        let scheme = url.get_scheme();
        let no_access = url_s2::url_util::get_no_access_schemes();
        if no_access
            .iter()
            .any(|name| name.as_bytes() == scheme.as_slice())
            && !url.scheme_is(b"about")
        {
            if !self.opaque() {
                return false;
            }
            if !self.tuple.is_valid() {
                return true;
            }
        }

        if url.is_standard() {
            let url_tuple = if url.scheme_is_file_system() {
                match url.inner_url() {
                    Some(inner) => SchemeHostPort::from_gurl(deps, inner),
                    None => SchemeHostPort::default(),
                }
            } else {
                SchemeHostPort::from_gurl(deps, url)
            };
            return url_tuple == self.tuple;
        } else if url.scheme_is_blob() {
            if !self.tuple.is_valid() {
                return true;
            }
            let inner = GURL::from_bytes(deps, url.get_content_piece(deps));
            let url_tuple = SchemeHostPort::from_gurl(deps, &inner);
            return url_tuple == self.tuple;
        }

        debug_assert!(!url.is_standard());
        if url.scheme_is(b"about") {
            return true;
        }
        if url.scheme_is(b"data") {
            return self.opaque();
        }
        if !self.tuple.is_valid() {
            return true;
        }
        SchemeHostPort::from_gurl(deps, url) == self.tuple
    }

    /// `GetTupleOrPrecursorTupleIfOpaque`.
    pub fn get_tuple_or_precursor_tuple_if_opaque(&self) -> &SchemeHostPort {
        &self.tuple
    }

    /// `DomainIs`: whether the host is `canonical_domain` or a subdomain of it.
    pub fn domain_is(&self, canonical_domain: &[u8]) -> bool {
        !self.opaque() && url_s2::url_util::domain_is(self.tuple.host(), canonical_domain)
    }

    /// `DeriveNewOpaqueOrigin`: a new opaque origin with this origin as its
    /// precursor.
    pub fn derive_new_opaque_origin(&self) -> Origin {
        Self::from_nonce_and_tuple(Nonce::new(), self.tuple.clone())
    }

    /// `GetNonceForTesting`.
    pub fn get_nonce_for_testing(&self) -> Option<UnguessableToken> {
        self.get_nonce_for_serialization()
    }

    /// `GetDebugString`: the serialization with the precursor, for logs. The
    /// nonce is left out when `include_nonce` is false.
    pub fn get_debug_string(&self, include_nonce: bool) -> Vec<u8> {
        let mut out = self.serialize();
        if !self.opaque() {
            if self.scheme() == b"file" {
                out.extend_from_slice(b" [internally: ");
                out.extend_from_slice(&self.tuple.serialize());
                out.push(b']');
            }
            return out;
        }

        out.extend_from_slice(b" [internally:");
        if include_nonce {
            out.extend_from_slice(b" (");
            match self.nonce.as_ref().and_then(Nonce::raw_token) {
                None => out.extend_from_slice(b"nonce TBD"),
                Some(token) => out.extend_from_slice(token.to_string().as_bytes()),
            }
            out.push(b')');
        }
        if !self.tuple.is_valid() {
            out.extend_from_slice(b" anonymous]");
        } else {
            out.extend_from_slice(b" derived from ");
            out.extend_from_slice(&self.tuple.serialize());
            out.push(b']');
        }
        out
    }

    /// `SerializeWithNonce`: the origin as base64, which keeps the nonce of an
    /// opaque origin. `None` if the origin cannot be serialized.
    pub fn serialize_with_nonce(&self) -> Option<String> {
        if !self.opaque() && !self.tuple.is_valid() {
            return None;
        }

        let mut pickle = PickleWriter::new();
        pickle.write_string(&self.tuple.serialize())?;
        if let Some(nonce) = &self.nonce {
            let token = nonce.token().token();
            pickle.write_u64(token.high);
            pickle.write_u64(token.low);
        }
        Some(base64_encode(&pickle.into_bytes()?))
    }

    /// `Deserialize`: the origin that [`Origin::serialize_with_nonce`] wrote.
    /// `None` if the value is not one.
    pub fn deserialize<D: UrlFunctions>(deps: &D, value: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(value).ok()?;
        let data = base64_decode(text)?;
        let mut reader = PickleIterator::with_data(&data);

        let pickled_url = reader.read_string_piece()?;
        let url = GURL::from_bytes(deps, pickled_url);
        // Anything after the URL is the nonce of an opaque origin.
        let is_opaque = !reader.reached_end();
        let tuple = SchemeHostPort::from_gurl(deps, &url);

        if !is_opaque {
            if !tuple.is_valid() {
                return None;
            }
            return Some(Self::from_tuple(tuple));
        }

        let high = reader.read_u64()?;
        let low = reader.read_u64()?;
        let token = UnguessableToken::deserialize(high, low)?;
        Some(Self::from_nonce_and_tuple(Nonce::from_token(token), tuple))
    }

    /// `WriteIntoTrace`: writes the debug string into a trace value.
    pub fn write_into_trace(&self, context: impl TracedValue) {
        context.write_string(&String::from_utf8_lossy(&self.get_debug_string(true)));
    }

    /// `EstimateMemoryUsage`.
    pub fn estimate_memory_usage(&self) -> usize {
        self.tuple.estimate_memory_usage()
    }
}

impl fmt::Display for Origin {
    /// `operator<<` for an origin: its debug string, with the nonce.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            String::from_utf8_lossy(&self.get_debug_string(true))
        )
    }
}

/// `IsSameOriginWith(const GURL& a, const GURL& b)`.
pub fn is_same_origin_with<D: UrlFunctions>(deps: &D, a: &GURL, b: &GURL) -> bool {
    Origin::create(deps, a).is_same_origin_with(&Origin::create(deps, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IDNA for tests that use ASCII only, which never needs it.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    #[test]
    fn default_is_opaque() {
        let origin = Origin::default();
        assert!(origin.opaque());
        assert_eq!(origin.scheme(), b"");
        assert_eq!(origin.host(), b"");
        assert_eq!(origin.port(), 0);
        assert_eq!(origin.serialize(), b"null");
    }

    #[test]
    fn opaque_origins_compare_by_nonce() {
        let a = Origin::default();
        let b = Origin::default();
        assert_ne!(a, b);
        assert_eq!(a, a.clone());
    }

    #[test]
    fn tuple_origin_serializes_without_default_port() {
        let origin = Origin::unsafely_create_tuple_origin_without_normalization(
            &NoIdna,
            b"https",
            b"example.com",
            443,
        );
        let origin = origin.unwrap_or_default();
        assert!(!origin.opaque());
        assert_eq!(origin.serialize(), b"https://example.com");
        assert_eq!(origin.scheme(), b"https");
        assert_eq!(origin.port(), 443);
    }

    #[test]
    fn unsafe_tuple_rejects_bad_input() {
        assert!(Origin::unsafely_create_tuple_origin_without_normalization(
            &NoIdna,
            b"https",
            b"exa mple.com",
            443,
        )
        .is_none());
    }

    #[test]
    fn file_origin_serializes_as_file_scheme() {
        let origin = Origin::create_from_normalized_tuple(b"file".to_vec(), Vec::new(), 0);
        assert_eq!(origin.serialize(), b"file://");
        assert_eq!(
            origin.get_debug_string(false),
            b"file:// [internally: file://]"
        );
    }

    #[test]
    fn derived_opaque_origin_keeps_its_precursor() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.example".to_vec(), 443);
        let derived = origin.derive_new_opaque_origin();
        assert!(derived.opaque());
        assert_eq!(derived.host(), b"");
        assert_eq!(
            derived.get_tuple_or_precursor_tuple_if_opaque().host(),
            b"a.example"
        );
        assert!(origin.domain_is(b"example"));
        assert!(!derived.domain_is(b"example"));
    }

    #[test]
    fn nonce_without_token_has_no_raw_token() {
        let nonce = Nonce::new();
        assert_eq!(nonce.raw_token(), None);
        assert_eq!(nonce.to_string(), "(nonce TBD)");
        let _ = nonce.token();
        assert!(nonce.raw_token().is_some());
    }
}
