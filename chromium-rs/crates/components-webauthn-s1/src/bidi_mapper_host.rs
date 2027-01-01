// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bidi_mapper/host/bidi_mapper_host.h`: the types and the
//! interface of the host that runs the BiDi mapper in a browser context.
//!
//! The implementation (`bidi_mapper_host_impl.cc`) is not in this slice. The
//! `Create` of the C++ is [`create`], which takes the starter of the host as a
//! [`BidiMapperHostFactory`]. The browser context belongs to that factory.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;

use crate::bidi_mapper_features::CHROME_DRIVER_EXTENSION_API;

/// `bidi_mapper::TabAccessLevel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TabAccessLevel {
    #[default]
    None,
    /// Commands and events that only read the state of the navigable.
    Read,
    /// `Read`, and commands that change the navigable.
    Write,
}

/// `bidi_mapper::NavigableAccessLevels`: the level of each navigable, by its ID.
/// A `BTreeMap` iterates in key order, as `base::flat_map` does.
pub type NavigableAccessLevels = BTreeMap<String, TabAccessLevel>;

/// `BidiMapperHost::FailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureReason {
    /// The embedder does not allow attaching to the mapper over the DevTools
    /// protocol during startup, e.g. because DevTools are disabled by policy.
    /// Reported only via `on_failed`. A runtime DevTools detachment reports
    /// `Failed` via `on_closed`.
    NotAllowed,
    /// The mapper could not be loaded or started, or was closed unexpectedly
    /// after startup (it crashed, was navigated away, was detached from
    /// DevTools, or encountered a protocol error).
    Failed,
}

/// `BidiMapperHost::RequestAccessResult`. `reason` optionally says why the
/// request is refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestAccessResult {
    pub approved: bool,
    pub reason: Option<String>,
}

/// `BidiMapperHost::RequestAccessCallback`.
pub type RequestAccessCallback = Box<dyn FnOnce(RequestAccessResult)>;

/// `BidiMapperHost::Client`. Its methods are called asynchronously, and never
/// after the host is destroyed.
pub trait BidiMapperHostClient {
    /// Called once when the mapper has started.
    fn on_started(&mut self);

    /// Called once if the mapper failed to start. The host does nothing and can
    /// only be destroyed.
    fn on_failed(&mut self, reason: FailureReason);

    /// Receives the BiDi messages sent by the remote end, as JSON text.
    fn on_message(&mut self, message: String);

    /// Called at most once, when a started host stops working: the BiDi session
    /// ended (`reason` is `None`), or the mapper crashed or was closed
    /// unexpectedly (`reason` is set). A closed host does nothing; it can only
    /// be destroyed.
    fn on_closed(&mut self, reason: Option<FailureReason>);

    /// Called when a restricted session requests access with
    /// `goog:session.requestAccess`. `navigables` has the highest level that the
    /// request needs in each navigable. The client approves or refuses the whole
    /// request with `callback`.
    fn on_access_requested(
        &mut self,
        navigables: &NavigableAccessLevels,
        callback: RequestAccessCallback,
    );
}

/// `bidi_mapper::BidiMapperHost`: a running host.
pub trait BidiMapperHost {
    /// The session ID that the host assigns in the `session.new` response. It
    /// is available at creation and does not change.
    fn session_id(&self) -> &str;

    /// Sends a BiDi message, as JSON text, to the remote end. Only called after
    /// `on_started`. A message to a host that has closed is dropped.
    fn send_bidi_message(&mut self, message: &str);

    /// Tells the mapper that the access of its restricted session changed.
    /// `navigables` has the new level of each changed navigable. Does nothing
    /// unless the host is running.
    fn notify_access_changed(&mut self, navigables: &NavigableAccessLevels, reason: Option<String>);
}

/// Starts the hosts of one embedder. It owns the browser context.
pub trait BidiMapperHostFactory {
    /// Creates and starts a host that runs the mapper. `privileged_feature_id`
    /// identifies the privileged features of the WebContents that runs it.
    fn start(
        &self,
        privileged_feature_id: i32,
        client: Rc<RefCell<dyn BidiMapperHostClient>>,
    ) -> Box<dyn BidiMapperHost>;
}

/// `BidiMapperHost::IsEnabled`: true if hosts can be created, that is if
/// `features::kChromeDriverExtensionApi` is enabled in `features`.
pub fn is_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CHROME_DRIVER_EXTENSION_API)
}

/// `BidiMapperHost::Create`: creates and starts a host, or returns `None`
/// unless [`is_enabled`].
pub fn create<F: BidiMapperHostFactory>(
    features: &FeatureList,
    factory: &F,
    privileged_feature_id: i32,
    client: Rc<RefCell<dyn BidiMapperHostClient>>,
) -> Option<Box<dyn BidiMapperHost>> {
    if !is_enabled(features) {
        return None;
    }
    Some(factory.start(privileged_feature_id, client))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default() {
        assert!(!is_enabled(&FeatureList::default()));
    }

    #[test]
    fn enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&CHROME_DRIVER_EXTENSION_API, true);
        assert!(is_enabled(&features));
    }

    #[test]
    fn disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&CHROME_DRIVER_EXTENSION_API, false);
        assert!(!is_enabled(&features));
    }

    struct NullClient;

    impl BidiMapperHostClient for NullClient {
        fn on_started(&mut self) {}
        fn on_failed(&mut self, _reason: FailureReason) {}
        fn on_message(&mut self, _message: String) {}
        fn on_closed(&mut self, _reason: Option<FailureReason>) {}
        fn on_access_requested(
            &mut self,
            _navigables: &NavigableAccessLevels,
            _callback: RequestAccessCallback,
        ) {
        }
    }

    struct FakeHost;

    impl BidiMapperHost for FakeHost {
        fn session_id(&self) -> &str {
            "fake"
        }
        fn send_bidi_message(&mut self, _message: &str) {}
        fn notify_access_changed(
            &mut self,
            _navigables: &NavigableAccessLevels,
            _reason: Option<String>,
        ) {
        }
    }

    struct CountingFactory {
        starts: RefCell<i32>,
    }

    impl BidiMapperHostFactory for CountingFactory {
        fn start(
            &self,
            _privileged_feature_id: i32,
            _client: Rc<RefCell<dyn BidiMapperHostClient>>,
        ) -> Box<dyn BidiMapperHost> {
            *self.starts.borrow_mut() += 1;
            Box::new(FakeHost)
        }
    }

    #[test]
    fn create_returns_nothing_unless_enabled() {
        let factory = CountingFactory {
            starts: RefCell::new(0),
        };
        let client: Rc<RefCell<dyn BidiMapperHostClient>> = Rc::new(RefCell::new(NullClient));
        assert!(create(&FeatureList::default(), &factory, 1, Rc::clone(&client)).is_none());
        assert_eq!(*factory.starts.borrow(), 0);

        let mut features = FeatureList::default();
        features.set_enabled(&CHROME_DRIVER_EXTENSION_API, true);
        let host = create(&features, &factory, 1, client);
        assert!(host.is_some());
        assert_eq!(*factory.starts.borrow(), 1);
    }
}
