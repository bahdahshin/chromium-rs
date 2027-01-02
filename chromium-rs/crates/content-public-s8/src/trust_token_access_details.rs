// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/trust_token_access_details.{h,cc}`: one
//! access to Trust Tokens, as the network service reports it.

use chromium_mojom::services::network::public::mojom::trust_token_access_observer::TrustTokenAccessDetails as MojomAccessDetails;
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenOperationType;
use chromium_mojom::url::mojom::origin::Origin as MojomOrigin;
use url_s3::origin::Origin;

/// `content::TrustTokenAccessDetails`. A default value has an opaque origin,
/// no issuer, and `blocked` set to false, as the C++ default constructor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustTokenAccessDetails {
    pub origin: Origin,
    pub r#type: TrustTokenOperationType,
    pub issuer: Option<Origin>,
    pub blocked: bool,
}

impl TrustTokenAccessDetails {
    /// `TrustTokenAccessDetails(origin, type, issuer, blocked)`.
    pub fn new(
        origin: Origin,
        r#type: TrustTokenOperationType,
        issuer: Option<Origin>,
        blocked: bool,
    ) -> Self {
        Self {
            origin,
            r#type,
            issuer,
            blocked,
        }
    }

    /// `TrustTokenAccessDetails(details)`: the fields of the mojom value. The
    /// signing variant has no issuer, so `issuer` stays unset.
    ///
    /// `convert_origin` is the conversion of a mojom origin to a url origin. It
    /// is a function of the network crates. `None` when it fails, which
    /// makes this function return `None`.
    pub fn from_mojom(
        details: &MojomAccessDetails,
        convert_origin: impl Fn(&MojomOrigin) -> Option<Origin>,
    ) -> Option<Self> {
        match details {
            MojomAccessDetails::Issuance(issuance) => Some(Self {
                origin: convert_origin(&issuance.origin)?,
                r#type: TrustTokenOperationType::kIssuance,
                issuer: match &issuance.issuer {
                    Some(issuer) => Some(convert_origin(issuer)?),
                    None => None,
                },
                blocked: issuance.blocked,
            }),
            MojomAccessDetails::Redemption(redemption) => Some(Self {
                origin: convert_origin(&redemption.origin)?,
                r#type: TrustTokenOperationType::kRedemption,
                issuer: match &redemption.issuer {
                    Some(issuer) => Some(convert_origin(issuer)?),
                    None => None,
                },
                blocked: redemption.blocked,
            }),
            MojomAccessDetails::Signing(signing) => Some(Self {
                origin: convert_origin(&signing.origin)?,
                r#type: TrustTokenOperationType::kSigning,
                issuer: None,
                blocked: signing.blocked,
            }),
        }
    }
}
