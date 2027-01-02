// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/observation_record.h`.

use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use crypto_s1::hash::SHA256_SIZE;

/// `content::ResponseSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResponseSource {
    #[default]
    Network,
    Cache,
}

impl ResponseSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: ResponseSource = ResponseSource::Cache;
}

/// `content::MimeFamily`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MimeFamily {
    #[default]
    Other,
    Script,
    Css,
    Font,
    Image,
}

impl MimeFamily {
    /// `kMaxValue`.
    pub const MAX_VALUE: MimeFamily = MimeFamily::Image;
}

/// `content::ObservationRecord`: one response that the broker observed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObservationRecord {
    pub body_hash: [u8; SHA256_SIZE],
    pub body_size: u64,
    pub destination: RequestDestination,
    pub mime_family: MimeFamily,
    /// Network isolation partition of the factory that loaded this response.
    /// `None` is the empty token of the C++ default constructor.
    pub partition_key: Option<UnguessableToken>,
    /// `base::FastHash()` of the final response URL with the fragment
    /// stripped, used to distinguish same-URL duplicates from cross-URL
    /// duplicates.
    pub url_hash: u64,
    /// Bitmask of `EligibilityFailureReason` values, or `kEligible` (0) when
    /// the response is eligible for deduplication.
    pub ineligibility_reasons: u32,
    pub renderer_process_id: i32,
    /// Wall time spent streaming the body through the broker.
    pub pump_duration: TimeDelta,
    /// Thread CPU time spent pumping and hashing the body.
    pub pump_cpu_time: TimeDelta,
    pub response_source: ResponseSource,
}
