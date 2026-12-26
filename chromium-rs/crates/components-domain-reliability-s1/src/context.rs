// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declaration in components/domain_reliability/context.h.
//! `DomainReliabilityContext` is implemented in context.cc, which is not in
//! this slice. The context manager and the monitor use it through the trait
//! `DomainReliabilityContext`, and a factory supplied by the caller creates
//! the contexts.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use url_s3::origin::Origin;

use crate::beacon::Beacon;
use crate::config::Config;
use crate::dispatcher::DomainReliabilityDispatcher;
use crate::scheduler::Params;
use crate::uploader::SharedUploader;
use crate::util::MockableTime;

/// `DomainReliabilityContext::UploadAllowedCallback`.
pub type UploadAllowedCallback = Rc<dyn Fn(&Origin, Box<dyn FnOnce(bool)>)>;

/// What a context needs from the monitor, in the order of the C++ constructor.
pub struct ContextDeps {
    pub time: Rc<dyn MockableTime>,
    pub scheduler_params: Params,
    pub upload_reporter_string: String,
    /// The last network change time, shared with the context manager.
    pub last_network_change_time: Rc<Cell<TimeTicks>>,
    pub upload_allowed_callback: UploadAllowedCallback,
    pub dispatcher: DomainReliabilityDispatcher,
    pub uploader: SharedUploader,
}

/// The per-domain context of the Domain Reliability client.
pub trait DomainReliabilityContext {
    /// `DomainReliabilityContext::config`.
    fn config(&self) -> &Config;

    /// `DomainReliabilityContext::OnBeacon`.
    fn on_beacon(&mut self, beacon: Box<Beacon>);

    /// `DomainReliabilityContext::ClearBeacons`.
    fn clear_beacons(&mut self);

    /// `DomainReliabilityContext::GetQueuedBeaconsForTesting`.
    fn get_queued_beacons_for_testing(&self) -> Vec<&Beacon>;
}

/// Creates a context for a config. The caller implements the context itself.
pub type ContextFactory = Box<dyn Fn(ContextDeps, Config) -> Box<dyn DomainReliabilityContext>>;
