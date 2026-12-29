// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/receiver_handler_delegate.h`.
//!
//! This file is an interface only. The objects that it returns are not ported
//! here, so they are associated types.

use google_apis_common_s1::base_requests::RequestSender;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

/// `ash::boca_receiver::ReceiverHandlerDelegate`: what the receiver handler
/// needs from its owner.
pub trait ReceiverHandlerDelegate {
    /// `boca::FCMHandler`, the Firebase Cloud Messaging handler.
    type FcmHandler: ?Sized;
    /// `boca::SpotlightRemotingClientManager`.
    type SpotlightRemotingClientManager: ?Sized;

    /// `GetFcmHandler`. `None` is a null pointer in C++.
    fn get_fcm_handler(&self) -> Option<&Self::FcmHandler>;

    /// `CreateRequestSender`: a new sender for the requests of `requester_id`.
    /// `None` is a null pointer in C++.
    fn create_request_sender(
        &self,
        requester_id: &str,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> Option<Box<dyn RequestSender>>;

    /// `GetRemotingClient`. `None` is a null pointer in C++.
    fn get_remoting_client(&self) -> Option<&Self::SpotlightRemotingClientManager>;

    /// `IsAppEnabled`: whether the app at `url` is enabled.
    fn is_app_enabled(&mut self, url: &str) -> bool;
}
