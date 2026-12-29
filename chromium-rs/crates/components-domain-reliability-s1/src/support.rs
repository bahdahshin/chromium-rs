// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Functions of the component that this slice calls but that are not in this
//! slice: `util.cc`, `quic_error_mapping.cc`, `google_configs.cc`,
//! `baked_in_configs.cc`, `scheduler.cc`, `uploader.cc`, and the `net` helpers
//! that need a feature list or a suffix graph.
//!
//! The caller supplies them through this trait, so the logic around them is
//! ported here.

use net_base_s1::net_error_details::QuicErrorCode;
use net_base_s4::isolation_info::IsolationInfo;
use net_http_9::http_connection_info::HttpConnectionInfo;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::config::Config;
use crate::monitor::RequestView;
use crate::scheduler::Params;

/// The functions that other files of the component provide.
pub trait Support {
    /// `GetDomainReliabilityBeaconStatus` (util.cc). Returns `None` where the C++
    /// returns false.
    fn beacon_status(&self, net_error: i32, http_response_code: i32) -> Option<String>;

    /// `GetDomainReliabilityProtocol` (util.cc).
    fn protocol(&self, connection_info: HttpConnectionInfo, ssl_info_populated: bool) -> String;

    /// `SanitizeURLForReport` (util.cc).
    fn sanitize_url_for_report(
        &self,
        beacon_url: &GURL,
        collector_url: &GURL,
        path_prefixes: &[String],
    ) -> GURL;

    /// `GetDomainReliabilityBeaconQuicError` (quic_error_mapping.cc).
    fn beacon_quic_error(&self, error: QuicErrorCode) -> String;

    /// `MaybeGetGoogleConfig` (google_configs.cc).
    fn maybe_get_google_config(&self, host: &str) -> Option<Config>;

    /// `kBakedInJsonConfigs` (baked_in_configs.cc), one JSON document per entry.
    fn baked_in_json_configs(&self) -> Vec<String>;

    /// `DomainReliabilityScheduler::Params::GetFromFieldTrialsOrDefaults`
    /// (scheduler.cc).
    fn scheduler_params(&self) -> Params;

    /// `DomainReliabilityUploader::GetURLRequestUploadDepth` (uploader.cc).
    fn url_request_upload_depth(&self, request: &dyn RequestView) -> i32;

    /// `net::HttpCache::IsSplitCacheEnabled()`.
    fn is_split_cache_enabled(&self) -> bool;

    /// `net::IsolationInfo::Create(kOther, top, frame, SiteForCookies())`. The
    /// public-suffix graph is supplied by the caller.
    fn create_upload_isolation_info(
        &self,
        top_frame_origin: &Origin,
        frame_origin: &Origin,
    ) -> IsolationInfo;
}
