// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webrtc_diagnostics.h`: the interface to the
//! WebRTC diagnostics of the browser.
//!
//! The C++ class is an interface with one static accessor. The accessor
//! `GetInstance` returns the object of the implementation, which is in another
//! slice, so it is not ported here.

use std::rc::Weak;

use chromium_base::value::{Dict, Value};
use content_public_s1::child_process_id::ChildProcessId;
use content_public_s2::browser_context::BrowserContext;
use url_s3::origin::Origin;

/// `WebRtcDiagnostics::kMaxFilterOrigins`.
pub const MAX_FILTER_ORIGINS: usize = 128;

/// `WebRtcDiagnostics::StartCaptureResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartCaptureResult {
    Success,
    AlreadyCapturing,
    InvalidOrigin,
    TooManyOrigins,
    Unavailable,
}

/// `WebRtcDiagnostics::StopCaptureResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopCaptureResult {
    Success,
    NotCapturing,
}

/// `WebRtcDiagnostics::GetSnapshotResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetSnapshotResult {
    Success,
    NotCapturing,
    InvalidOrigin,
    TooManyOrigins,
}

/// `WebRtcDiagnostics::Observer`: every method has an empty default body, as
/// in the C++ code.
pub trait WebRtcDiagnosticsObserver {
    fn on_peer_connection_added(
        &self,
        _pc_id: &str,
        _data: &Value,
        _matched_client_ids: &[String],
    ) {
    }

    fn on_peer_connection_removed(&self, _pc_id: &str, _matched_client_ids: &[String]) {}

    fn on_snapshot_truncated(&self, _dropped_log: i32, _dropped_stats: i32, _dropped_media: i32) {}

    fn on_capture_stopped(&self, _stopped_client_id: &str) {}
}

/// `content::WebRtcDiagnostics`.
pub trait WebRtcDiagnostics {
    /// `StartCaptureForClient`.
    fn start_capture_for_client<C: BrowserContext>(
        &self,
        context: &C,
        client_id: &str,
        origins: Vec<Origin>,
    ) -> StartCaptureResult;

    /// `StopCaptureForClient`.
    fn stop_capture_for_client<C: BrowserContext>(
        &self,
        context: &C,
        client_id: &str,
    ) -> StopCaptureResult;

    /// `GetSnapshot`. The callback gets the snapshot when the result is
    /// `GetSnapshotResult::Success`.
    fn get_snapshot<C: BrowserContext>(
        &self,
        context: &C,
        client_id: &str,
        origins: &[Origin],
        callback: Box<dyn FnOnce(Dict)>,
    ) -> GetSnapshotResult;

    /// `IsCapturingForClient`.
    fn is_capturing_for_client<C: BrowserContext>(&self, context: &C, client_id: &str) -> bool;

    /// `GetCapturingClients`.
    fn get_capturing_clients<C: BrowserContext>(&self, context: &C) -> Vec<String>;

    /// `GetFilterOriginsForClient`: `None` if the client is not known.
    fn get_filter_origins_for_client<C: BrowserContext>(
        &self,
        context: &C,
        client_id: &str,
    ) -> Option<Vec<Origin>>;

    /// `GetOriginForPeerConnection`.
    fn get_origin_for_peer_connection<C: BrowserContext>(
        &self,
        context: &C,
        pc_id: &str,
    ) -> Option<Origin>;

    /// `GetRenderProcessIdForPeerConnection`.
    fn get_render_process_id_for_peer_connection<C: BrowserContext>(
        &self,
        context: &C,
        pc_id: &str,
    ) -> Option<ChildProcessId>;

    /// `AddObserver`. The observer is held weakly.
    fn add_observer<C: BrowserContext>(
        &self,
        context: &C,
        observer: Weak<dyn WebRtcDiagnosticsObserver>,
    );

    /// `RemoveObserver`.
    fn remove_observer<C: BrowserContext>(
        &self,
        context: &C,
        observer: &Weak<dyn WebRtcDiagnosticsObserver>,
    );
}
