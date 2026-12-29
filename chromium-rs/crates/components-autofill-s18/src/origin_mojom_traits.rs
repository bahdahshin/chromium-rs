// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/mojom/origin_mojom_traits.h` and `.cc`: how an `url::Origin`
//! is sent and read as the `url.mojom.Origin` struct.
//!
//! The C++ `StructTraits` reads the fields of the Mojo data view. This port
//! takes the fields that `Read()` reads as an [`OriginData`], because the
//! data view itself is not in any crate.

use chromium_base::token::UnguessableToken;
use third_party_api::icu::Idna;
use url_s3::origin::{Nonce, Origin};

/// The fields that `StructTraits<url::mojom::OriginDataView, url::Origin>::Read`
/// reads from the message: `scheme`, `host`, `port` and `nonce_if_opaque`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OriginData<'a> {
    pub scheme: &'a [u8],
    pub host: &'a [u8],
    pub port: u16,
    pub nonce_if_opaque: Option<UnguessableToken>,
}

/// `scheme(const url::Origin& r)`: the scheme of the tuple, or of the precursor
/// tuple if the origin is opaque.
pub fn scheme(origin: &Origin) -> &[u8] {
    origin.get_tuple_or_precursor_tuple_if_opaque().scheme()
}

/// `host(const url::Origin& r)`.
pub fn host(origin: &Origin) -> &[u8] {
    origin.get_tuple_or_precursor_tuple_if_opaque().host()
}

/// `port(const url::Origin& r)`.
pub fn port(origin: &Origin) -> u16 {
    origin.get_tuple_or_precursor_tuple_if_opaque().port()
}

/// `nonce_if_opaque(const url::Origin& r)`: the nonce's token, as
/// `GetNonceForSerialization()` gives it. `url-s3` keeps that method private
/// and returns the same value from `get_nonce_for_testing()`, which is used
/// here.
pub fn nonce_if_opaque(origin: &Origin) -> Option<UnguessableToken> {
    origin.get_nonce_for_testing()
}

/// `StructTraits::Read`: builds the origin from the fields of the message.
///
/// Returns `None` where the C++ returns `false`: when the parts are not
/// canonical, so that the caller closes the pipe. An opaque origin is built
/// when `nonce_if_opaque` is set, and a tuple origin otherwise.
pub fn read(idna: &dyn Idna, data: OriginData<'_>) -> Option<Origin> {
    match data.nonce_if_opaque {
        Some(token) => Origin::unsafely_create_opaque_origin_without_normalization(
            idna,
            data.scheme,
            data.host,
            data.port,
            Nonce::from_token(token),
        ),
        None => Origin::unsafely_create_tuple_origin_without_normalization(
            idna,
            data.scheme,
            data.host,
            data.port,
        ),
    }
}
