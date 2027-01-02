// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/referrer_type_converters.h` and `.cc`.
//!
//! The `mojo::TypeConverter` specialisations become two functions in each
//! direction.

use chromium_mojom::third_party::blink::public::mojom::loader::referrer::Referrer as BlinkReferrer;
use chromium_mojom::url::mojom::url::Url;
use content_public_s2::referrer::Referrer;
use url_s2::url_util::UrlFunctions;

/// `TypeConverter<blink::mojom::ReferrerPtr, content::Referrer>::Convert`.
pub fn to_blink_referrer(input: &Referrer) -> BlinkReferrer {
    // A GURL spec is ASCII: its canonical form is percent-encoded, so the
    // conversion keeps every byte.
    BlinkReferrer {
        url: Url {
            url: String::from_utf8_lossy(input.url.spec()).into_owned(),
        },
        policy: input.policy,
    }
}

/// `TypeConverter<content::Referrer, blink::mojom::ReferrerPtr>::Convert`. A null
/// pointer gives the default referrer.
pub fn from_blink_referrer<D: UrlFunctions>(deps: &D, input: Option<&BlinkReferrer>) -> Referrer {
    match input {
        None => Referrer::default(),
        Some(referrer) => Referrer::from_blink(deps, referrer),
    }
}
