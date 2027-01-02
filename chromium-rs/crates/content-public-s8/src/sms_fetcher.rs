// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/sms_fetcher.h`: the interface to fetch
//! one-time codes from SMS messages.
//!
//! `SmsFetcher::Get` is a static accessor whose implementation is in another
//! slice, so it is not ported here.

use std::rc::Weak;

use content_public_s7::stand_ins::RenderFrameHost;
use url_s3::origin::Origin;

/// `SmsFetchFailureType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SmsFetchFailureType {
    NoFailure = 0,
    SmsNotParsedOtpFormatRegexNotMatch = 1,
    SmsNotParsedHostAndPortNotParsed = 2,
    SmsNotParsedGurlNotValid = 3,
    PromptTimeout = 4,
    PromptCancelled = 5,
    BackendNotAvailable = 6,
    CrossDeviceFailure = 7,
}

impl SmsFetchFailureType {
    /// `kMaxValue`.
    pub const MAX_VALUE: SmsFetchFailureType = SmsFetchFailureType::CrossDeviceFailure;
}

/// `SmsFetcher::UserConsent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserConsent {
    NotObtained,
    Obtained,
}

/// `SmsFetcher::Subscriber`.
pub trait SmsFetcherSubscriber {
    /// `OnReceive`. The code is the bytes of the message body, which are not
    /// necessarily UTF-8.
    fn on_receive(&self, origin_list: &[Origin], one_time_code: &[u8], user_consent: UserConsent);

    /// `OnFailure`.
    fn on_failure(&self, failure_type: SmsFetchFailureType);
}

/// `content::SmsFetcher`.
pub trait SmsFetcher {
    /// `Subscribe(origin_list, subscriber)`. The subscriber is held weakly.
    fn subscribe(&self, origin_list: &[Origin], subscriber: Weak<dyn SmsFetcherSubscriber>);

    /// `Subscribe(origin_list, subscriber, render_frame_host)`.
    fn subscribe_for_frame(
        &self,
        origin_list: &[Origin],
        subscriber: Weak<dyn SmsFetcherSubscriber>,
        render_frame_host: &dyn RenderFrameHost,
    );

    /// `Unsubscribe`.
    fn unsubscribe(&self, origin_list: &[Origin], subscriber: &Weak<dyn SmsFetcherSubscriber>);

    /// `HasSubscribers`.
    fn has_subscribers(&self) -> bool;
}
