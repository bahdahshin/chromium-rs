// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/public/proto_stream/oauth_stream_connection_delegate.{h,cc}`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_stream_transport_s1::stream_connection_delegate::{
    DefaultStreamConnectionDelegate, StreamConnectionDelegate,
};

use crate::identity::IdentityManagerForStream;
use crate::oauth_stream_connection_delegate::OAuthStreamConnectionDelegate;

/// `CreateOAuthStreamConnectionDelegate()`. Without an inner delegate, the
/// default one is used. An empty `token_fetch_latency_histogram` records
/// nothing.
pub fn create_oauth_stream_connection_delegate<I: IdentityManagerForStream>(
    inner: Option<Box<dyn StreamConnectionDelegate>>,
    identity_manager: Rc<I>,
    oauth_consumer_id: OAuthConsumerId,
    token_fetch_latency_histogram: String,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Box<dyn StreamConnectionDelegate> {
    let inner: Box<dyn StreamConnectionDelegate> = match inner {
        Some(inner) => inner,
        None => Box::new(DefaultStreamConnectionDelegate),
    };
    Box::new(OAuthStreamConnectionDelegate::new(
        inner,
        identity_manager,
        oauth_consumer_id,
        token_fetch_latency_histogram,
        histograms,
        clock,
    ))
}
