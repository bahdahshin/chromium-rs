// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/web_ui/web_ui_info_singleton_event_observer.h`.
//!
//! The header has only pure virtual methods, so it is a trait. The events
//! go to `chrome://safe-browsing` through [`WebUiInfoSingletonEventObserverDelegate`].
//!
//! The structs of `web_ui::` (`ClientPhishingRequestAndToken`,
//! `LoginReputationClientRequestAndToken`, `URTLookupRequest`,
//! `HPRTLookupRequest` and `DeepScanDebugData`) are defined in
//! `safe_browsing_ui_util.h`, which no crate has. The trait takes them as
//! associated types.

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use chromium_proto::components::enterprise::common::proto::upload_request_response::UploadEventsRequest;
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ClientDownloadRequest, ClientDownloadResponse, ClientPhishingResponse,
    ClientSafeBrowsingReportRequest, LoginReputationClientResponse,
};
use chromium_proto::components::safe_browsing::core::common::proto::realtimeapi::RTLookupResponse;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::SearchHashesResponse;
use chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse;
use chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics;
use components_safe_browsing_s1::download_check_result::DownloadCheckResult;
use url_s2::gurl::GURL;

use crate::v5_get_hash_protocol_manager::V5GetHashLookup;

/// `WebUIInfoSingletonEventObserver::Delegate`: sends events to the
/// `chrome://safe-browsing` page.
pub trait WebUiInfoSingletonEventObserverDelegate {
    /// `GetFormattedTailoredVerdictOverride()`.
    fn get_formatted_tailored_verdict_override(&mut self) -> Dict;

    /// `SendEventToHandler(std::string_view, base::Value)`.
    fn send_event_to_handler(&mut self, event_name: &str, value: Value);

    /// `SendEventToHandler(std::string_view, base::ListValue&)`.
    fn send_event_to_handler_list(&mut self, event_name: &str, list: &mut List);

    /// `SendEventToHandler(std::string_view, base::DictValue)`.
    fn send_event_to_handler_dict(&mut self, event_name: &str, dict: Dict);
}

/// `WebUIInfoSingletonEventObserver`: one `Notify...` method for each event
/// that the page shows. The C++ overloads have distinct names here.
pub trait WebUiInfoSingletonEventObserver {
    /// `web_ui::ClientPhishingRequestAndToken`.
    type ClientPhishingRequestAndToken;
    /// `web_ui::LoginReputationClientRequestAndToken`.
    type LoginReputationClientRequestAndToken;
    /// `web_ui::URTLookupRequest`.
    type UrtLookupRequest;
    /// `web_ui::HPRTLookupRequest`.
    type HprtLookupRequest;
    /// `web_ui::DeepScanDebugData`.
    type DeepScanDebugData;

    /// `NotifyDownloadUrlCheckedJsListener`.
    fn notify_download_url_checked_js_listener(
        &mut self,
        gurl: &[GURL],
        result: DownloadCheckResult,
    );

    /// `NotifyClientDownloadRequestJsListener`.
    fn notify_client_download_request_js_listener(
        &mut self,
        client_download_request: &ClientDownloadRequest,
    );

    /// `NotifyClientDownloadResponseJsListener`.
    fn notify_client_download_response_js_listener(
        &mut self,
        client_download_response: &ClientDownloadResponse,
    );

    /// `NotifyClientPhishingRequestJsListener`.
    fn notify_client_phishing_request_js_listener(
        &mut self,
        client_phishing_request: &Self::ClientPhishingRequestAndToken,
    );

    /// `NotifyClientPhishingResponseJsListener`.
    fn notify_client_phishing_response_js_listener(
        &mut self,
        client_phishing_response: &ClientPhishingResponse,
    );

    /// `NotifyCSBRRJsListener`.
    fn notify_csbrr_js_listener(&mut self, csbrr: &ClientSafeBrowsingReportRequest);

    /// `NotifyPGEventJsListener`.
    fn notify_pg_event_js_listener(&mut self, event: &UserEventSpecifics);

    /// `NotifySecurityEventJsListener`.
    fn notify_security_event_js_listener(&mut self, event: &GaiaPasswordReuse);

    /// `NotifyPGPingJsListener`.
    fn notify_pg_ping_js_listener(
        &mut self,
        token: i32,
        request: &Self::LoginReputationClientRequestAndToken,
    );

    /// `NotifyPGResponseJsListener`.
    fn notify_pg_response_js_listener(
        &mut self,
        token: i32,
        response: &LoginReputationClientResponse,
    );

    /// `NotifyURTLookupPingJsListener`.
    fn notify_urt_lookup_ping_js_listener(&mut self, token: i32, request: &Self::UrtLookupRequest);

    /// `NotifyURTLookupResponseJsListener`.
    fn notify_urt_lookup_response_js_listener(&mut self, token: i32, response: &RTLookupResponse);

    /// `NotifyHPRTLookupPingJsListener`.
    fn notify_hprt_lookup_ping_js_listener(
        &mut self,
        token: i32,
        request: &Self::HprtLookupRequest,
    );

    /// `NotifyHPRTLookupResponseJsListener`.
    fn notify_hprt_lookup_response_js_listener(
        &mut self,
        token: i32,
        response: &SearchHashesResponse,
    );

    /// `NotifyLogMessageJsListener`.
    fn notify_log_message_js_listener(&mut self, timestamp: Time, message: &str);

    /// `NotifyReportingEventJsListener(const base::DictValue&)`.
    fn notify_reporting_event_js_listener(&mut self, event: &Dict);

    /// `NotifyReportingEventJsListener(const UploadEventsRequest&, const
    /// base::DictValue&)`.
    fn notify_reporting_event_with_result_js_listener(
        &mut self,
        event: &UploadEventsRequest,
        result: &Dict,
    );

    /// `NotifyV5GetHashLookupJsListener`.
    fn notify_v5_get_hash_lookup_js_listener(&mut self, lookup: &V5GetHashLookup);

    /// `NotifyDeepScanJsListener`. Compiled for the desktop builds, which have
    /// `SAFE_BROWSING_DOWNLOAD_PROTECTION`.
    fn notify_deep_scan_js_listener(&mut self, token: &str, request: &Self::DeepScanDebugData);

    /// `NotifyTailoredVerdictOverrideJsListener`.
    fn notify_tailored_verdict_override_js_listener(&mut self);
}
