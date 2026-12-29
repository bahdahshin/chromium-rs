// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_vary_data.{h,cc}`.
//!
//! `HttpVaryData` holds a digest over the request headers named by a `Vary`
//! response header. It does not keep the header values, so the digest is the
//! only thing that is persisted.

use chromium_base::pickle::{Pickle, PickleIterator};
use net_http_s1::http_request_headers::{HttpRequestHeaders, AUTHORIZATION};
use net_http_s1::http_response_headers::HttpResponseHeaders;

/// `Md5Hash`: the 16-byte legacy MD5 digest.
pub type Md5Hash = [u8; 16];

/// `Sha256Hash`: the 32-byte SHA-256 digest.
pub type Sha256Hash = [u8; 32];

/// `crypto::obsolete::Md5::kSize`.
pub const MD5_SIZE: usize = 16;

/// `crypto::hash::kSha256Size`.
pub const SHA256_SIZE: usize = 32;

/// The hash functions used by `HttpVaryData`. The implementation is supplied
/// by the caller. This crate implements no cryptography.
pub trait VaryDigest {
    /// `crypto::hash::Hash(kSha256)` over `data`.
    fn sha256(&self, data: &[u8]) -> Sha256Hash;
    /// `crypto::obsolete::Md5` over `data`.
    fn md5(&self, data: &[u8]) -> Md5Hash;
}

/// `HttpVaryData::HashType`. The values are persisted to disk and must not
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HashType {
    Md5 = 0,
    Sha256 = 1,
}

/// The digest held by `HttpVaryData`: `std::variant<Md5Hash, Sha256Hash>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VaryHash {
    Md5(Md5Hash),
    Sha256(Sha256Hash),
}

/// `MakeMd5HasherForHttpVaryData`.
///
/// The C++ hash context is replaced by the bytes that will be hashed. Each
/// field is appended to the buffer and the digest is taken once at the end.
/// The result is the same as the streaming hash in C++.
pub fn make_md5_hasher_for_http_vary_data() -> Vec<u8> {
    Vec::new()
}

/// `HttpVaryData`: a digest over the request headers named by `Vary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpVaryData {
    /// `hash_`. A default object holds a zeroed MD5 digest, as in C++.
    hash: VaryHash,
    /// `is_valid_`: true when `hash` holds meaningful data.
    is_valid: bool,
}

impl Default for HttpVaryData {
    fn default() -> Self {
        Self::new()
    }
}

/// `AddField`: appends the value of one request header, then a `\n`. The
/// `\n` cannot appear in a header line, so two different lists of values do
/// not give the same input.
fn add_field(request_headers: &HttpRequestHeaders, request_header: &[u8], out: &mut Vec<u8>) {
    let value = request_headers
        .get_header(request_header)
        .unwrap_or_default();
    out.extend_from_slice(&value);
    out.push(b'\n');
}

/// `UpdateVaryContext`: adds the request header named by each `Vary` line of
/// the response. Returns false if there is no `Vary` line.
fn update_vary_context(
    request_headers: &HttpRequestHeaders,
    response_headers: &HttpResponseHeaders,
    out: &mut Vec<u8>,
) -> bool {
    let mut processed_header = false;
    let mut iter = 0usize;
    while let Some(request_header) = response_headers.enumerate_header(Some(&mut iter), b"vary") {
        // The caller handles "*" before this function is called.
        add_field(request_headers, request_header, out);
        processed_header = true;
    }
    processed_header
}

/// `HandleAsVaryStar`: true for `Vary: *`, and for a `Vary` that names
/// `Authorization`. The cache cannot see authorization headers, so it treats
/// such a response as always needing validation.
fn handle_as_vary_star(response_headers: &HttpResponseHeaders) -> bool {
    response_headers.has_header_value(b"vary", b"*")
        || response_headers.has_header_value(b"vary", AUTHORIZATION)
}

impl HttpVaryData {
    /// `HttpVaryData::HttpVaryData`.
    pub fn new() -> Self {
        Self {
            hash: VaryHash::Md5([0; MD5_SIZE]),
            is_valid: false,
        }
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// `hash_type()`. Panics in C++ if the variant is neither kind. Rust has no
    /// other variant, so this cannot fail.
    pub fn hash_type(&self) -> HashType {
        match self.hash {
            VaryHash::Md5(_) => HashType::Md5,
            VaryHash::Sha256(_) => HashType::Sha256,
        }
    }

    /// `HttpVaryData::Init`. Returns true if a non-empty `Vary` header was
    /// found, or if the response is `Vary: *` or names `Authorization`. The
    /// object is valid after a true result. The C++ default is `kSHA256`, so
    /// the caller passes it.
    pub fn init(
        &mut self,
        digest: &dyn VaryDigest,
        request_headers: &HttpRequestHeaders,
        response_headers: &HttpResponseHeaders,
        hash_type: HashType,
    ) -> bool {
        self.is_valid = false;
        // `Vary: *` is noticed in MatchesRequest, so the digest is never
        // compared. It is zeroed so that no uninitialized data is persisted.
        if handle_as_vary_star(response_headers) {
            self.hash = VaryHash::Sha256([0; SHA256_SIZE]);
            self.is_valid = true;
            return true;
        }
        let mut input = Vec::new();
        if !update_vary_context(request_headers, response_headers, &mut input) {
            return false;
        }
        self.hash = match hash_type {
            HashType::Sha256 => VaryHash::Sha256(digest.sha256(&input)),
            HashType::Md5 => VaryHash::Md5(digest.md5(&input)),
        };
        self.is_valid = true;
        true
    }

    /// `HttpVaryData::InitFromPickle`. Reads the digest from `iter`. The
    /// first form is an old entry: exactly 16 bytes of raw MD5. Otherwise the
    /// hash type comes first, then the digest. Any other type fails. On failure
    /// the object is invalid, and the iterator may have moved.
    pub fn init_from_pickle(&mut self, iter: &mut PickleIterator<'_>) -> bool {
        self.is_valid = false;
        // An old-style entry is a pickle with exactly 16 bytes left. The
        // probe in C++ reads 16 bytes and then one more to check for the end.
        if iter.remaining_bytes() == MD5_SIZE {
            let Some(bytes) = iter.read_bytes(MD5_SIZE) else {
                return false;
            };
            let Ok(md5) = Md5Hash::try_from(bytes) else {
                return false;
            };
            self.hash = VaryHash::Md5(md5);
            self.is_valid = true;
            return true;
        }
        // New-style entry: the hash type, then the digest.
        let Some(read_hash_type) = iter.read_int() else {
            return false;
        };
        if read_hash_type == HashType::Sha256 as i32 {
            let Some(bytes) = iter.read_bytes(SHA256_SIZE) else {
                return false;
            };
            let Ok(sha) = Sha256Hash::try_from(bytes) else {
                return false;
            };
            self.hash = VaryHash::Sha256(sha);
        } else if read_hash_type == HashType::Md5 as i32 {
            let Some(bytes) = iter.read_bytes(MD5_SIZE) else {
                return false;
            };
            let Ok(md5) = Md5Hash::try_from(bytes) else {
                return false;
            };
            self.hash = VaryHash::Md5(md5);
        } else {
            // Invalid hash type.
            return false;
        }
        self.is_valid = true;
        true
    }

    /// `HttpVaryData::Persist`. Writes the hash type, then the digest. Its
    /// C++ `DCHECK(is_valid())` is not checked here, so an invalid object
    /// writes its zeroed digest.
    pub fn persist(&self, pickle: &mut Pickle) {
        pickle.write_int(self.hash_type() as i32);
        match self.hash {
            VaryHash::Md5(md5) => pickle.write_bytes(&md5),
            VaryHash::Sha256(sha) => pickle.write_bytes(&sha),
        }
    }

    /// `HttpVaryData::MatchesRequest`. `Vary: *` never matches. A digest is
    /// made again with the same hash type, and compared.
    pub fn matches_request(
        &self,
        digest: &dyn VaryDigest,
        request_headers: &HttpRequestHeaders,
        cached_response_headers: &HttpResponseHeaders,
    ) -> bool {
        if handle_as_vary_star(cached_response_headers) {
            return false;
        }
        let mut new_vary_data = HttpVaryData::new();
        if !new_vary_data.init(
            digest,
            request_headers,
            cached_response_headers,
            self.hash_type(),
        ) {
            // The object may come from a cache written before crbug.com/469675
            // was fixed.
            return false;
        }
        new_vary_data.hash == self.hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;
    use std::sync::Arc;

    /// A test double. It is not a real hash: it only needs to be deterministic
    /// and to depend on every byte of the input.
    struct FakeDigest;

    impl VaryDigest for FakeDigest {
        fn sha256(&self, data: &[u8]) -> Sha256Hash {
            let mut out = [0u8; SHA256_SIZE];
            for (i, b) in data.iter().enumerate() {
                let slot = i % SHA256_SIZE;
                out[slot] = out[slot].wrapping_mul(31).wrapping_add(*b).wrapping_add(1);
            }
            out
        }

        fn md5(&self, data: &[u8]) -> Md5Hash {
            let mut out = [0u8; MD5_SIZE];
            for (i, b) in data.iter().enumerate() {
                let slot = i % MD5_SIZE;
                out[slot] = out[slot].wrapping_mul(17).wrapping_add(*b).wrapping_add(3);
            }
            out
        }
    }

    /// A response with the given header lines, as `name`, `value` pairs.
    fn response(lines: &[(&str, &str)]) -> Arc<HttpResponseHeaders> {
        let mut builder = Builder::new(HttpVersion::new(1, 1), b"200 OK");
        for (name, value) in lines {
            builder.add_header(name.as_bytes(), value.as_bytes());
        }
        builder.build()
    }

    fn request(lines: &[(&str, &str)]) -> HttpRequestHeaders {
        let mut headers = HttpRequestHeaders::new();
        for (name, value) in lines {
            headers.set_header(name.as_bytes(), value.as_bytes());
        }
        headers
    }

    #[test]
    fn is_invalid() {
        let vary = HttpVaryData::new();
        assert!(!vary.is_valid());
        assert_eq!(HashType::Md5, vary.hash_type());
    }

    #[test]
    fn does_vary() {
        let digest = FakeDigest;
        let res = response(&[("Vary", "foo")]);
        let mut vary = HttpVaryData::new();
        assert!(vary.init(&digest, &request(&[("foo", "1")]), &res, HashType::Sha256));
        assert!(vary.is_valid());
        assert!(!vary.matches_request(&digest, &request(&[("foo", "2")]), &res));
        assert!(vary.matches_request(&digest, &request(&[("foo", "1")]), &res));
    }

    #[test]
    fn does_vary_star_never_matches() {
        let digest = FakeDigest;
        let res = response(&[("Vary", "*")]);
        let mut vary = HttpVaryData::new();
        assert!(vary.init(&digest, &request(&[]), &res, HashType::Sha256));
        assert!(!vary.matches_request(&digest, &request(&[]), &res));
    }

    #[test]
    fn does_vary_authorization() {
        let digest = FakeDigest;
        let res = response(&[("Vary", "Authorization")]);
        let mut vary = HttpVaryData::new();
        assert!(vary.init(&digest, &request(&[]), &res, HashType::Sha256));
        assert!(!vary.matches_request(&digest, &request(&[]), &res));
    }

    #[test]
    fn doesnt_vary_without_vary_header() {
        let digest = FakeDigest;
        let res = response(&[("Content-Length", "3")]);
        let mut vary = HttpVaryData::new();
        assert!(!vary.init(&digest, &request(&[]), &res, HashType::Sha256));
        assert!(!vary.is_valid());
    }

    #[test]
    fn persist_and_load_both_hash_types() {
        let digest = FakeDigest;
        let res = response(&[("Vary", "foo")]);
        for hash_type in [HashType::Md5, HashType::Sha256] {
            let mut vary = HttpVaryData::new();
            assert!(vary.init(&digest, &request(&[("foo", "1")]), &res, hash_type));
            let mut pickle = Pickle::new();
            vary.persist(&mut pickle);
            let mut loaded = HttpVaryData::new();
            assert!(loaded.init_from_pickle(&mut pickle.iter()));
            assert_eq!(hash_type, loaded.hash_type());
            assert!(loaded.matches_request(&digest, &request(&[("foo", "1")]), &res));
        }
    }

    #[test]
    fn init_from_invalid_pickle() {
        // An empty pickle has no hash type.
        let pickle = Pickle::new();
        let mut vary = HttpVaryData::new();
        assert!(!vary.init_from_pickle(&mut pickle.iter()));
        assert!(!vary.is_valid());

        // An unknown hash type fails.
        let mut pickle = Pickle::new();
        pickle.write_int(7);
        pickle.write_bytes(&[0; 40]);
        let mut vary = HttpVaryData::new();
        assert!(!vary.init_from_pickle(&mut pickle.iter()));
    }

    #[test]
    fn init_from_old_format_pickle() {
        // Old entries hold exactly 16 bytes of MD5.
        let mut pickle = Pickle::new();
        pickle.write_bytes(&[9; MD5_SIZE]);
        let mut vary = HttpVaryData::new();
        assert!(vary.init_from_pickle(&mut pickle.iter()));
        assert_eq!(HashType::Md5, vary.hash_type());
    }

    // The other cases of http_vary_data_unittest.cc.

    #[test]
    fn is_invalid_only_without_vary() {
        let cases: [(&[(&str, &str)], bool); 4] = [
            (&[], false),
            (&[("Vary", "*")], true),
            (&[("Vary", "cookie, *, bar")], true),
            (&[("Vary", "cookie"), ("Foo", "1"), ("Vary", "*")], true),
        ];
        for (lines, expected) in cases {
            let mut vary = HttpVaryData::new();
            let valid = vary.init(
                &FakeDigest,
                &request(&[]),
                &response(lines),
                HashType::Sha256,
            );
            assert_eq!(valid, expected, "{lines:?}");
            assert_eq!(vary.is_valid(), expected, "{lines:?}");
        }
    }

    #[test]
    fn multiple_init() {
        let request = request(&[("Foo", "1"), ("bar", "23")]);
        let mut vary = HttpVaryData::new();
        let varying = response(&[("Vary", "foo, bar")]);
        assert!(vary.init(&FakeDigest, &request, &varying, HashType::Sha256));
        assert!(!vary.init(&FakeDigest, &request, &response(&[]), HashType::Sha256));
        assert!(!vary.is_valid());
    }

    #[test]
    fn does_vary_2() {
        let res = response(&[("Vary", "foo, bar")]);
        let mut vary = HttpVaryData::new();
        let first = request(&[("Foo", "1"), ("bar", "23")]);
        assert!(vary.init(&FakeDigest, &first, &res, HashType::Sha256));
        let second = request(&[("Foo", "12"), ("bar", "3")]);
        assert!(!vary.matches_request(&FakeDigest, &second, &res));
    }

    #[test]
    fn doesnt_vary_2() {
        let first = request(&[("Foo", "1"), ("bAr", "2")]);
        let second = request(&[("Foo", "1"), ("baR", "2")]);
        let one_line = response(&[("Vary", "foo, bar")]);
        let two_lines = response(&[("Vary", "foo"), ("Vary", "bar")]);
        for hash_type in [HashType::Md5, HashType::Sha256] {
            let mut vary = HttpVaryData::new();
            assert!(vary.init(&FakeDigest, &first, &one_line, hash_type));
            assert!(vary.matches_request(&FakeDigest, &second, &two_lines));
        }
    }

    #[test]
    fn doesnt_vary_by_cookie_for_redirect() {
        let mut builder = Builder::new(HttpVersion::new(1, 1), b"301 Moved");
        builder.add_header(b"Location", b"x");
        let mut vary = HttpVaryData::new();
        let request = request(&[("Cookie", "1")]);
        assert!(!vary.init(&FakeDigest, &request, &builder.build(), HashType::Sha256));
    }

    #[test]
    fn persist_old_format_as_new_format() {
        let mut md5 = [0; MD5_SIZE];
        md5[..3].copy_from_slice(&[1, 2, 3]);
        let mut old_pickle = Pickle::new();
        old_pickle.write_bytes(&md5);
        let mut vary = HttpVaryData::new();
        assert!(vary.init_from_pickle(&mut old_pickle.iter()));
        let mut new_pickle = Pickle::new();
        vary.persist(&mut new_pickle);
        let mut iter = new_pickle.iter();
        assert_eq!(iter.read_int(), Some(HashType::Md5 as i32));
        assert_eq!(iter.read_bytes(MD5_SIZE), Some(md5.as_slice()));
    }

    #[test]
    fn random_pickle_is_invalid() {
        let mut pickle = Pickle::new();
        pickle.write_int(12345);
        pickle.write_string(b"foo");
        assert!(!HttpVaryData::new().init_from_pickle(&mut pickle.iter()));
    }
}
