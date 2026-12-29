// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/invalidations/sync_invalidations_service.h`.

use std::rc::Rc;

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_base_2::DataTypeSet;

/// Data types that are newly marked as interesting are passed to this callback.
pub type InterestedDataTypesAppliedCallback = Rc<dyn Fn(&DataTypeSet)>;

/// `SyncInvalidationsService`: registers with FCM to obtain a token, which the
/// server uses to send invalidations. It also handles the incoming invalidations,
/// and lets listeners subscribe to them.
///
/// The C++ listener, token observer and interested data types handler classes
/// are not in this slice. The trait takes each one as an associated type. The
/// C++ raw pointers are `Rc`s here, and their identity is compared with
/// `Rc::ptr_eq`.
pub trait SyncInvalidationsService: KeyedService {
    /// `InvalidationsListener`.
    type InvalidationsListener: ?Sized;
    /// `FCMRegistrationTokenObserver`.
    type FcmRegistrationTokenObserver: ?Sized;
    /// `InterestedDataTypesHandler`.
    type InterestedDataTypesHandler: ?Sized;

    /// Starts handling incoming invalidations and obtains an FCM token if the
    /// service has none.
    fn start_listening(&mut self);

    /// Stops listening to invalidations. The FCM registration token is kept.
    fn stop_listening(&mut self);

    /// Stops listening to invalidations and removes the FCM registration token.
    fn stop_listening_permanently(&mut self);

    /// Adds a listener that is notified of each new incoming invalidation. Does
    /// nothing if the listener was already added. When a listener is added, the
    /// messages that were received before are replayed immediately.
    fn add_listener(&mut self, listener: &Rc<Self::InvalidationsListener>);

    /// Whether the listener was added.
    fn has_listener(&mut self, listener: &Rc<Self::InvalidationsListener>) -> bool;

    /// Removes a listener. Does nothing if it was not added.
    fn remove_listener(&mut self, listener: &Rc<Self::InvalidationsListener>);

    /// Adds an FCM token change observer.
    fn add_token_observer(&mut self, observer: &Rc<Self::FcmRegistrationTokenObserver>);

    /// Removes an FCM token change observer.
    fn remove_token_observer(&mut self, observer: &Rc<Self::FcmRegistrationTokenObserver>);

    /// The FCM registration token. `None` is returned if the token has been
    /// requested but not received yet. An empty string is returned if the
    /// device is not listening to invalidations.
    fn get_fcm_registration_token(&self) -> Option<String>;

    /// Calls `callback` once the push channel has completed its initial startup
    /// connection and drained its queued messages. Must only be called while
    /// listening. `callback` is not called if listening stops first, or if the
    /// connection never succeeds.
    fn wait_for_initial_connection_ready(&mut self, callback: Box<dyn FnOnce()>);

    /// Sets the handler of the interested data types changes. `None` removes the
    /// handler. There can be at most one handler.
    fn set_interested_data_types_handler(
        &mut self,
        handler: Option<Rc<Self::InterestedDataTypesHandler>>,
    );

    /// The data types for which the device receives invalidations. `None` until
    /// [`SyncInvalidationsService::set_interested_data_types`] is called once.
    fn get_interested_data_types(&self) -> Option<DataTypeSet>;

    /// Sets the data types for which the device receives invalidations.
    fn set_interested_data_types(&mut self, data_types: &DataTypeSet);

    /// Sets the callback that is called when additional interested data types
    /// are committed.
    fn set_committed_additional_interested_data_types_callback(
        &mut self,
        callback: InterestedDataTypesAppliedCallback,
    );
}
