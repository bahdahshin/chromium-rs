// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/monitor.{h,cc}.
//!
//! The C++ monitor reads a `net::URLRequest` and creates its own uploader and
//! time source. Here the request is read through `RequestView`, the uploader
//! and the time source are passed in, and the functions of other files come
//! from `Support`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::net_error_list::OK;
use net_base_s4::isolation_info::IsolationInfo;
use net_base_s5::network_change_notifier::{
    ConnectionType, NetworkChangeNotifier, NetworkChangeObserver,
};
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_socket_s1::connection_attempts::{ConnectionAttempt, ConnectionAttempts};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::beacon::Beacon;
use crate::clear_mode::DomainReliabilityClearMode;
use crate::config::Config;
use crate::context::{ContextFactory, DomainReliabilityContext, UploadAllowedCallback};
use crate::context_manager::DomainReliabilityContextManager;
use crate::dispatcher::DomainReliabilityDispatcher;
use crate::support::Support;
use crate::uploader::{DomainReliabilityUploader, SharedUploader};
use crate::util::MockableTime;

/// The parts of a finished request that the monitor reads. The request itself
/// is a `net::URLRequest`, which is not in this slice.
pub trait RequestView {
    /// `URLRequest::url`.
    fn url(&self) -> GURL;

    /// `URLRequest::isolation_info`.
    fn isolation_info(&self) -> IsolationInfo;

    /// `URLRequest::response_info`.
    fn response_info(&self) -> HttpResponseInfo;

    /// `URLRequest::allow_credentials`.
    fn allow_credentials(&self) -> bool;

    /// `URLRequest::GetConnectionAttempts`.
    fn connection_attempts(&self) -> ConnectionAttempts;

    /// `URLRequest::GetLoadTimingInfo`. Default when there is none.
    fn load_timing_info(&self) -> LoadTimingInfo;

    /// `URLRequest::PopulateNetErrorDetails`.
    fn net_error_details(&self) -> NetErrorDetails;

    /// `URLRequest::GetTransactionRemoteEndpoint`. `None` when there is none.
    fn transaction_remote_endpoint(&self) -> Option<IPEndPoint>;
}

/// `DomainReliabilityMonitor::RequestInfo`: what the monitor keeps of a
/// request.
#[derive(Clone)]
pub struct RequestInfo {
    pub url: GURL,
    pub isolation_info: IsolationInfo,
    pub net_error: i32,
    pub response_info: HttpResponseInfo,
    pub allow_credentials: bool,
    pub load_timing_info: LoadTimingInfo,
    pub connection_attempts: ConnectionAttempts,
    pub remote_endpoint: IPEndPoint,
    pub upload_depth: i32,
    pub details: NetErrorDetails,
}

impl Default for RequestInfo {
    /// The C++ default constructor leaves the net error indeterminate. Here it
    /// is `OK`.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            isolation_info: IsolationInfo::new_empty(),
            net_error: OK,
            response_info: HttpResponseInfo::default(),
            allow_credentials: false,
            load_timing_info: LoadTimingInfo::default(),
            connection_attempts: Vec::new(),
            remote_endpoint: IPEndPoint::default(),
            upload_depth: 0,
            details: NetErrorDetails::default(),
        }
    }
}

impl RequestInfo {
    /// `RequestInfo(const net::URLRequest& request, int net_error)`.
    pub fn new(request: &dyn RequestView, net_error: i32, support: &dyn Support) -> Self {
        let load_timing_info = request.load_timing_info();
        let details = request.net_error_details();
        // Without a remote endpoint the C++ uses a default IPEndPoint.
        let remote_endpoint = request.transaction_remote_endpoint().unwrap_or_default();
        Self {
            url: request.url(),
            isolation_info: request.isolation_info(),
            net_error,
            response_info: request.response_info(),
            // This ignores cookie blocking by the NetworkDelegate, but probably
            // should not. Unclear if it's worth fixing.
            allow_credentials: request.allow_credentials(),
            load_timing_info,
            connection_attempts: request.connection_attempts(),
            remote_endpoint,
            upload_depth: support.url_request_upload_depth(request),
            details,
        }
    }

    /// `RequestInfo::ShouldReportRequest`.
    pub fn should_report_request(&self) -> bool {
        // Always report DR upload requests, even though they don't allow
        // credentials. They generate a beacon but do not necessarily trigger
        // an upload by themselves.
        if self.upload_depth > 0 {
            return true;
        }
        // Don't report requests that weren't supposed to send credentials.
        if !self.allow_credentials {
            return false;
        }
        // Report requests that accessed the network or failed with an error
        // code that Domain Reliability is interested in.
        if self.response_info.network_accessed {
            return true;
        }
        if self.net_error != OK {
            return true;
        }
        if self.details.quic_port_migration_detected {
            return true;
        }
        false
    }
}

/// `CreateBeaconFromAttempt`.
fn create_beacon_from_attempt(
    support: &dyn Support,
    beacon_template: &Beacon,
    attempt: &ConnectionAttempt,
) -> Option<Box<Beacon>> {
    let status = support.beacon_status(attempt.result, beacon_template.http_response_code)?;
    let mut beacon = Box::new(beacon_template.clone());
    beacon.status = status;
    beacon.chrome_error = attempt.result;
    beacon.server_ip = if attempt.endpoint.address().empty() {
        String::new()
    } else {
        attempt.endpoint.to_string()
    };
    Some(beacon)
}

/// Forwards network changes to the context manager's last change time. The
/// monitor registers this object, as the C++ monitor registers itself.
struct NetworkChangeForwarder {
    time: Rc<dyn MockableTime>,
    last_network_change_time: Rc<Cell<TimeTicks>>,
}

impl NetworkChangeObserver for NetworkChangeForwarder {
    fn on_network_changed(&self, _connection_type: ConnectionType) {
        self.last_network_change_time.set(self.time.now_ticks());
    }
}

/// The top-level object that measures requests and hands the measurements to
/// the proper context.
///
/// To initialize it fully, call `add_baked_in_configs` and `set_discard_uploads`
/// before using it.
pub struct DomainReliabilityMonitor {
    time: Rc<dyn MockableTime>,
    dispatcher: DomainReliabilityDispatcher,
    uploader: SharedUploader,
    context_manager: DomainReliabilityContextManager,
    support: Rc<dyn Support>,
    discard_uploads_set: bool,
    network_observer: Rc<dyn NetworkChangeObserver>,
}

impl DomainReliabilityMonitor {
    /// Creates a monitor. `uploader` is the uploader that the C++ creates from
    /// the URL request context, and `time` is the time source that the C++
    /// `ActualTime` provides by default.
    pub fn new(
        time: Rc<dyn MockableTime>,
        uploader: Box<dyn DomainReliabilityUploader>,
        upload_reporter_string: String,
        upload_allowed_callback: UploadAllowedCallback,
        support: Rc<dyn Support>,
        factory: ContextFactory,
    ) -> Self {
        let dispatcher = DomainReliabilityDispatcher::new(time.clone());
        let last_network_change_time = Rc::new(Cell::new(TimeTicks::default()));
        let mut context_manager = DomainReliabilityContextManager::new(
            time.clone(),
            upload_reporter_string,
            last_network_change_time.clone(),
            upload_allowed_callback,
            dispatcher.clone(),
            support.clone(),
            factory,
        );
        let uploader: SharedUploader = Rc::new(RefCell::new(uploader));
        context_manager.set_uploader(uploader.clone());
        let network_observer: Rc<dyn NetworkChangeObserver> = Rc::new(NetworkChangeForwarder {
            time: time.clone(),
            last_network_change_time,
        });
        NetworkChangeNotifier::add_network_change_observer(&network_observer);
        Self {
            time,
            dispatcher,
            uploader,
            context_manager,
            support,
            discard_uploads_set: false,
            network_observer,
        }
    }

    /// Shuts the monitor down prior to destruction. Ensures there are no
    /// pending uploads, to avoid lifetime issues at destruction.
    pub fn shutdown(&mut self) {
        self.uploader.borrow_mut().shutdown();
    }

    /// Populates the monitor with contexts that were configured at compile
    /// time. The Google configs are created on demand instead.
    pub fn add_baked_in_configs(&mut self) {
        for json in self.support.baked_in_json_configs() {
            let Some(config) = Config::from_json(&json) else {
                // Malformed JSON configs are a bug in the checked-in data.
                debug_assert!(false, "malformed baked-in config");
                continue;
            };
            self.context_manager.add_context_for_config(config);
        }
    }

    /// Sets whether the uploader discards uploads.
    pub fn set_discard_uploads(&mut self, discard_uploads: bool) {
        self.uploader
            .borrow_mut()
            .set_discard_uploads(discard_uploads);
        self.discard_uploads_set = true;
    }

    /// Called when `request` is about to follow a redirect. Records the
    /// redirect itself as a success, as well as the final request. Must be
    /// called after `set_discard_uploads`.
    pub fn on_before_redirect(&mut self, request: &dyn RequestView) {
        debug_assert!(self.discard_uploads_set);
        // The fact that a redirect is being followed indicates success.
        let info = RequestInfo::new(request, OK, self.support.as_ref());
        self.on_request_leg_complete(&info);
    }

    /// Called when `request` is complete. `started` should be true if the
    /// request was actually started before it was terminated, and `net_error`
    /// is its final result. Must be called after `set_discard_uploads`.
    pub fn on_completed(&mut self, request: &dyn RequestView, started: bool, net_error: i32) {
        debug_assert!(self.discard_uploads_set);
        if !started {
            return;
        }
        let request_info = RequestInfo::new(request, net_error, self.support.as_ref());
        self.on_request_leg_complete(&request_info);
        if request_info.response_info.network_accessed {
            // A request was just using the network, so now is a good time to
            // run any pending and eligible uploads.
            self.dispatcher.run_eligible_tasks();
        }
    }

    /// `NetworkChangeObserver::OnNetworkChanged`.
    pub fn on_network_changed(&self, _connection_type: ConnectionType) {
        self.context_manager
            .on_network_changed(self.time.now_ticks());
    }

    /// Removes browsing data for the origins matched by `origin_filter`. With
    /// `ClearBeacons`, leaves contexts in place but clears beacons. With
    /// `ClearContexts`, removes the contexts. A null filter matches all origins.
    pub fn clear_browsing_data(
        &mut self,
        mode: DomainReliabilityClearMode,
        origin_filter: Option<&dyn Fn(&Origin) -> bool>,
    ) {
        match mode {
            DomainReliabilityClearMode::ClearBeacons => {
                self.context_manager.clear_beacons(origin_filter);
            }
            DomainReliabilityClearMode::ClearContexts => {
                self.context_manager.remove_contexts(origin_filter);
            }
        }
    }

    /// Adds a context for `config` and returns it.
    pub fn add_context_for_testing(
        &mut self,
        config: Config,
    ) -> Option<&dyn DomainReliabilityContext> {
        self.context_manager.add_context_for_config(config)
    }

    /// The number of contexts.
    pub fn contexts_size_for_testing(&self) -> usize {
        self.context_manager.contexts_size_for_testing()
    }

    /// Forces all pending uploads to run now, even if their minimum delay has
    /// not yet passed.
    pub fn force_uploads_for_testing(&self) {
        self.dispatcher.run_all_tasks_for_testing();
    }

    /// Records `info` as if the request had completed.
    pub fn on_request_leg_complete_for_testing(&mut self, info: &RequestInfo) {
        self.on_request_leg_complete(info);
    }

    /// The context for the exact host `hostname`, if any.
    pub fn lookup_context_for_testing(
        &self,
        hostname: &str,
    ) -> Option<&dyn DomainReliabilityContext> {
        self.context_manager.get_context(hostname)
    }

    /// `OnRequestLegComplete`: creates a beacon for each connection attempt,
    /// and one for the request itself, and routes them to their contexts.
    fn on_request_leg_complete(&mut self, request: &RequestInfo) {
        // Check these again because unit tests call this directly.
        debug_assert!(self.discard_uploads_set);
        if !request.should_report_request() {
            return;
        }

        let response_code = match &request.response_info.headers {
            Some(headers) => headers.response_code(),
            None => -1,
        };

        let url_request_attempt =
            ConnectionAttempt::new(request.remote_endpoint.clone(), request.net_error);

        let mut beacon_template = Beacon::default();
        let ssl_info_populated = request.response_info.ssl_info.is_valid();
        beacon_template.protocol =
            if request.response_info.connection_info != HttpConnectionInfo::Unknown {
                self.support
                    .protocol(request.response_info.connection_info, ssl_info_populated)
            } else {
                // Use the connection info from the network error details if the
                // response is unavailable.
                self.support
                    .protocol(request.details.connection_info, ssl_info_populated)
            };
        beacon_template.quic_error = self
            .support
            .beacon_quic_error(request.details.quic_connection_error);
        beacon_template.http_response_code = response_code;
        beacon_template.start_time = request.load_timing_info.request_start;
        beacon_template.elapsed = self.time.now_ticks() - beacon_template.start_time;
        beacon_template.was_proxied = request.response_info.was_fetched_via_proxy();
        beacon_template.url = request.url.clone();
        if self.support.is_split_cache_enabled() && !request.isolation_info.is_empty() {
            // The upload is not a navigation, and it is sent without
            // credentials, so the site for cookies is empty. Both origins are
            // set for a non-empty IsolationInfo.
            if let (Some(top_frame_origin), Some(frame_origin)) = (
                request.isolation_info.top_frame_origin(),
                request.isolation_info.frame_origin(),
            ) {
                beacon_template.isolation_info = self
                    .support
                    .create_upload_isolation_info(top_frame_origin, frame_origin);
            }
        }
        beacon_template.upload_depth = request.upload_depth;
        beacon_template.details = request.details;

        // This is not foolproof: the same error can come from two attempts
        // (e.g. an SSL error during connection, and then an error that maps to
        // the same code during a read).
        let mut url_request_attempt_is_duplicate = false;
        for attempt in &request.connection_attempts {
            if attempt.result == url_request_attempt.result {
                url_request_attempt_is_duplicate = true;
            }
            if let Some(beacon) =
                create_beacon_from_attempt(self.support.as_ref(), &beacon_template, attempt)
            {
                self.context_manager.route_beacon(beacon);
            }
        }
        if url_request_attempt_is_duplicate {
            return;
        }

        if let Some(beacon) = create_beacon_from_attempt(
            self.support.as_ref(),
            &beacon_template,
            &url_request_attempt,
        ) {
            self.context_manager.route_beacon(beacon);
        }
    }
}

impl Drop for DomainReliabilityMonitor {
    /// Removes the network change observer.
    fn drop(&mut self) {
        NetworkChangeNotifier::remove_network_change_observer(&self.network_observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request that did not use the network and has no error. The C++
    /// `ShouldReportRequest` reports nothing for it, unless it is an upload.
    fn quiet_request() -> RequestInfo {
        RequestInfo {
            allow_credentials: true,
            net_error: OK,
            ..RequestInfo::default()
        }
    }

    #[test]
    fn upload_requests_are_always_reported() {
        // Upload requests do not allow credentials, and are reported anyway.
        let request = RequestInfo {
            allow_credentials: false,
            upload_depth: 1,
            ..quiet_request()
        };
        assert!(request.should_report_request());
    }

    #[test]
    fn requests_without_credentials_are_not_reported() {
        let mut request = quiet_request();
        request.allow_credentials = false;
        request.response_info.network_accessed = true;
        request.net_error = -105;
        assert!(!request.should_report_request());
    }

    #[test]
    fn quiet_request_is_not_reported() {
        assert!(!quiet_request().should_report_request());
    }

    #[test]
    fn request_that_used_the_network_is_reported() {
        let mut request = quiet_request();
        request.response_info.network_accessed = true;
        assert!(request.should_report_request());
    }

    #[test]
    fn request_with_an_error_is_reported() {
        let mut request = quiet_request();
        request.net_error = -105;
        assert!(request.should_report_request());
    }

    #[test]
    fn request_with_quic_port_migration_is_reported() {
        let mut request = quiet_request();
        request.details.quic_port_migration_detected = true;
        assert!(request.should_report_request());
    }
}
