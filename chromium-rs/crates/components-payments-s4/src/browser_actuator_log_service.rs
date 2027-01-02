// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_actuator/public/browser_actuator_log_service.{h,cc}`.
//!
//! `BrowserActuatorClient` and `BrowserActuatorFlow` are generated from the
//! protos `browser_actuator_flow.proto` and `logging_service.proto`, which no crate
//! generates. The trait takes them as associated types.

use components_feature_engagement_s1::keyed_service::KeyedService;

/// `browser_actuator::BrowserActuatorLogService`: uploads the flows of a
/// transport session when metrics reporting is enabled.
pub trait BrowserActuatorLogService: KeyedService {
    /// `BrowserActuatorClient`.
    type Client;
    /// `BrowserActuatorFlow`.
    type Flow;

    /// Uploads `flows` for the transport session `session_id`, when metrics
    /// reporting is enabled. The service sets `request_id` and `chrome_version`.
    /// Ignores calls when metrics reporting is disabled, or with an empty
    /// `session_id` or empty `flows`.
    fn record_flows(
        &mut self,
        session_id: &str,
        task_id: Option<i32>,
        client: Self::Client,
        flows: Vec<Self::Flow>,
    );
}
