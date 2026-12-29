// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/signed_certificate_timestamp_and_status_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::SignedCertificateTimestampAndStatus`.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp::SignedCertificateTimestamp as WireSct;
use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatus as Wire;
use net_ssl_s1::sct_status_flags::SctVerifyStatus;
use net_ssl_s1::signed_certificate_timestamp_and_status::{
    SignedCertificateTimestamp, SignedCertificateTimestampAndStatus,
};
use services_network_s11::signed_certificate_timestamp_mojom_traits::sct_from_mojom;
use services_network_s17::sct_status_flags_mojom_traits::{
    from_mojom as sct_status_from_mojom, to_mojom as sct_status_to_mojom,
};

/// The write direction of the SCT of a [`SignedCertificateTimestampAndStatus`].
///
/// The SCT fields (version, log id, timestamp, extensions, signature, origin
/// and log description) are not reachable through the marker trait
/// [`SignedCertificateTimestamp`] of `net_ssl_s1`, so the caller that holds the
/// concrete SCT type supplies its `StructTraits` as this trait.
pub trait SignedCertificateTimestampToMojom {
    /// The mojom SCT of `sct`. `None` where the C++ cannot write the value.
    fn sct_to_mojom(&self, sct: &dyn SignedCertificateTimestamp) -> Option<WireSct>;
}

/// `StructTraits<...>::sct`: the SCT, which is `None` for the null pointer.
pub fn sct(
    sct_and_status: &SignedCertificateTimestampAndStatus,
) -> Option<&Arc<dyn SignedCertificateTimestamp>> {
    sct_and_status.sct.as_ref()
}

/// `StructTraits<...>::status`.
pub fn status(sct_and_status: &SignedCertificateTimestampAndStatus) -> SctVerifyStatus {
    sct_and_status.status
}

/// `StructTraits<...>` as a wire struct: the SCT, then the status. A null SCT
/// has no mojom form (the mojom field is not nullable), and a status without a
/// mojom value (`SCT_STATUS_NONE`) is refused. Both give `None`, so the whole
/// `SSLInfo` is refused as well.
pub fn write(
    sct_and_status: &SignedCertificateTimestampAndStatus,
    sct_writer: &dyn SignedCertificateTimestampToMojom,
) -> Option<Wire> {
    let sct = sct_and_status.sct.as_deref()?;
    let status = sct_status_to_mojom(sct_and_status.status)?;
    Some(Wire {
        sct: sct_writer.sct_to_mojom(sct)?,
        status,
    })
}

/// `StructTraits<...>::Read`: the SCT is read first, then the status. A
/// refused SCT refuses the whole struct.
pub fn read(data: Wire) -> Option<SignedCertificateTimestampAndStatus> {
    let sct = sct_from_mojom(data.sct)?;
    let status = sct_status_from_mojom(data.status);
    let sct: Arc<dyn SignedCertificateTimestamp> = sct;
    Some(SignedCertificateTimestampAndStatus::new(Some(sct), status))
}
