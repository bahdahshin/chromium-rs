// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/signed_certificate_timestamp_mojom_traits.{h,cc}`.
//!
//! The C++ traits have two directions. The getters of `StructTraits` write a
//! `net::` value into a mojom message, and `Read` builds the `net::` value from
//! the message. Here they are [`digitally_signed_to_mojom`],
//! [`sct_to_mojom`] and their `from_mojom` partners. The C++ getters are read
//! inside these functions and are not separate functions.
//!
//! Differences from the C++:
//! - C++ `ToMojom` for an enum reaches `NOTREACHED()` for a value that the mojom
//!   has no name for. The `net::` version and origin are plain integers in Rust,
//!   so an unknown value gives `None` here, and [`sct_to_mojom`] gives `None`.
//! - A mojom `string` must be valid UTF-8. C++ `log_id` and `log_description`
//!   are byte strings, so [`sct_to_mojom`] gives `None` when they are not valid
//!   UTF-8. The C++ traits do not check this themselves. The mojo validation
//!   that rejects such a message on the receiving side is outside this crate.
//!   The check here is `str::from_utf8`.
//! - The C++ `Read` functions return false, and leave a partly filled output.
//!   The Rust functions return `None`.
//! - `scoped_refptr<SignedCertificateTimestamp>` is `Option<Arc<...>>`. A null
//!   value is `None`.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp as wire;
use net_cert_s2::signed_certificate_timestamp::{
    DigitallySigned, Origin, SignedCertificateTimestamp, Version,
};

/// C++ `StructTraits<DigitallySignedDataView, net::ct::DigitallySigned>`:
/// `ToMojom`. The `signature_scheme` and `signature` getters, in one function.
/// The scheme is passed on as it is, even when it is not implemented.
pub fn digitally_signed_to_mojom(obj: &DigitallySigned) -> wire::DigitallySigned {
    wire::DigitallySigned {
        signature_scheme: obj.signature_scheme,
        signature: obj.signature_data.clone(),
    }
}

/// C++ `StructTraits<DigitallySignedDataView, net::ct::DigitallySigned>::Read`.
/// An empty signature is rejected.
pub fn digitally_signed_from_mojom(data: wire::DigitallySigned) -> Option<DigitallySigned> {
    if data.signature.is_empty() {
        return None;
    }
    Some(DigitallySigned {
        signature_scheme: data.signature_scheme,
        signature_data: data.signature,
    })
}

/// C++ `EnumTraits<SCTVersion, SignedCertificateTimestamp::Version>::ToMojom`.
/// Only `V1` has a mojom value. Any other value gives `None`, where the C++
/// reaches `NOTREACHED()`.
pub fn sct_version_to_mojom(version: Version) -> Option<wire::SCTVersion> {
    if version == Version::V1 {
        Some(wire::SCTVersion::kV1)
    } else {
        None
    }
}

/// C++ `EnumTraits<SCTVersion, SignedCertificateTimestamp::Version>::FromMojom`.
pub fn sct_version_from_mojom(input: wire::SCTVersion) -> Version {
    match input {
        wire::SCTVersion::kV1 => Version::V1,
    }
}

/// C++ `EnumTraits<SCTOrigin, SignedCertificateTimestamp::Origin>::ToMojom`. The
/// three origins that have a mojom value map to it. `SCT_ORIGIN_MAX` and other
/// values give `None`, where the C++ reaches `NOTREACHED()`.
pub fn sct_origin_to_mojom(origin: Origin) -> Option<wire::SCTOrigin> {
    if origin == Origin::SCT_EMBEDDED {
        Some(wire::SCTOrigin::kEmbedded)
    } else if origin == Origin::SCT_FROM_TLS_EXTENSION {
        Some(wire::SCTOrigin::kFromTlsExtension)
    } else if origin == Origin::SCT_FROM_OCSP_RESPONSE {
        Some(wire::SCTOrigin::kFromOcspResponse)
    } else {
        None
    }
}

/// C++ `EnumTraits<SCTOrigin, SignedCertificateTimestamp::Origin>::FromMojom`.
pub fn sct_origin_from_mojom(input: wire::SCTOrigin) -> Origin {
    match input {
        wire::SCTOrigin::kEmbedded => Origin::SCT_EMBEDDED,
        wire::SCTOrigin::kFromTlsExtension => Origin::SCT_FROM_TLS_EXTENSION,
        wire::SCTOrigin::kFromOcspResponse => Origin::SCT_FROM_OCSP_RESPONSE,
    }
}

/// C++ `StructTraits<SignedCertificateTimestampDataView, scoped_refptr<...>>::IsNull`.
pub fn sct_is_null(sct: &Option<Arc<SignedCertificateTimestamp>>) -> bool {
    sct.is_none()
}

/// C++ `StructTraits<SignedCertificateTimestampDataView, scoped_refptr<...>>::SetToNull`.
pub fn sct_set_to_null(output: &mut Option<Arc<SignedCertificateTimestamp>>) {
    *output = None;
}

/// C++ `StructTraits<SignedCertificateTimestampDataView, scoped_refptr<...>>`
/// getters, in one function. The caller checks `sct_is_null` first. Returns
/// `None` when a value has no mojom form: an unknown version or origin, or a
/// `log_id` or `log_description` that is not valid UTF-8.
pub fn sct_to_mojom(sct: &SignedCertificateTimestamp) -> Option<wire::SignedCertificateTimestamp> {
    Some(wire::SignedCertificateTimestamp {
        version: sct_version_to_mojom(sct.version)?,
        log_id: std::str::from_utf8(&sct.log_id).ok()?.to_owned(),
        timestamp: sct.timestamp,
        extensions: sct.extensions.clone(),
        signature: digitally_signed_to_mojom(&sct.signature),
        origin: sct_origin_to_mojom(sct.origin)?,
        log_description: std::str::from_utf8(&sct.log_description).ok()?.to_owned(),
    })
}

/// C++ `StructTraits<SignedCertificateTimestampDataView, scoped_refptr<...>>::Read`.
/// The signature is read with `DigitallySigned::Read`, so an empty signature
/// gives `None`.
pub fn sct_from_mojom(
    data: wire::SignedCertificateTimestamp,
) -> Option<Arc<SignedCertificateTimestamp>> {
    let version = sct_version_from_mojom(data.version);
    let signature = digitally_signed_from_mojom(data.signature)?;
    Some(Arc::new(SignedCertificateTimestamp {
        version,
        log_id: data.log_id.into_bytes(),
        timestamp: data.timestamp,
        extensions: data.extensions,
        signature,
        origin: sct_origin_from_mojom(data.origin),
        log_description: data.log_description.into_bytes(),
    }))
}

#[cfg(test)]
mod tests;
