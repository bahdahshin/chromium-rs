// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/host_backend_delegate.{h,cc}`.
//!
//! The C++ class is a base class: the derived class sets and reads the host on
//! the back-end. Here the derived type implements [`HostBackendDelegate`] and
//! keeps a [`HostBackendDelegateBase`], which holds the observers.

use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromium_base::observers::ObserverList;

/// `HostBackendDelegate::Observer`. Each method does nothing by default.
pub trait HostBackendDelegateObserver {
    /// Called when the host has changed. The new host can be retrieved with
    /// `get_multi_device_host_from_backend`. It is called when the host changes
    /// from one device to another, from a device to none, or from none to a
    /// device. It is not called when a property of the host device changes.
    fn on_host_changed_on_backend(&self) {}

    /// Called when an attempt to set the MultiDevice host failed. The device whose
    /// attempt failed can be retrieved with `get_pending_host_request`.
    fn on_backend_request_failed(&self) {}

    /// Called when the pending host request has changed. It is also called when
    /// `has_pending_host_request` changes from true to false.
    fn on_pending_host_request_change(&self) {}
}

/// The observers of a host backend delegate. They are held weakly.
#[derive(Default)]
pub struct HostBackendDelegateBase {
    observer_list: ObserverList<dyn HostBackendDelegateObserver>,
}

impl HostBackendDelegateBase {
    /// Creates a base with no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn HostBackendDelegateObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn HostBackendDelegateObserver>) {
        self.observer_list.remove(observer);
    }

    /// `NotifyHostChangedOnBackend()`.
    pub fn notify_host_changed_on_backend(&self) {
        self.observer_list
            .notify(|observer| observer.on_host_changed_on_backend());
    }

    /// `NotifyBackendRequestFailed()`.
    pub fn notify_backend_request_failed(&self) {
        self.observer_list
            .notify(|observer| observer.on_backend_request_failed());
    }

    /// `NotifyPendingHostRequestChange()`.
    pub fn notify_pending_host_request_change(&self) {
        self.observer_list
            .notify(|observer| observer.on_pending_host_request_change());
    }
}

/// `HostBackendDelegate`.
pub trait HostBackendDelegate {
    /// The state that this delegate keeps for its observers.
    fn base(&self) -> &HostBackendDelegateBase;

    /// `AttemptToSetMultiDeviceHostOnBackend()`: attempts to set `host_device` as
    /// the host on the back-end. If `host_device` is `None`, the active host is
    /// removed. On success `on_host_changed_on_backend` is called. On failure
    /// `on_backend_request_failed` is called, and the attempt is retried until it
    /// succeeds or until this function is called with another device.
    fn attempt_to_set_multi_device_host_on_backend(
        &mut self,
        host_device: Option<&RemoteDeviceRef>,
    );

    /// `HasPendingHostRequest()`: whether a request to set the host has not
    /// completed yet.
    fn has_pending_host_request(&mut self) -> bool;

    /// `GetPendingHostRequest()`: the device that is pending to be the host. `None`
    /// means that the current host is pending removal. The C++ crashes if there
    /// is no pending request; implementers must do the same.
    fn get_pending_host_request(&self) -> Option<RemoteDeviceRef>;

    /// `GetMultiDeviceHostFromBackend()`: the host from the most recent device
    /// sync. `None` means there is no host on the back-end.
    fn get_multi_device_host_from_backend(&self) -> Option<RemoteDeviceRef>;

    /// `AddObserver()`. The delegate holds the observer weakly.
    fn add_observer(&self, observer: &Rc<dyn HostBackendDelegateObserver>) {
        self.base().add_observer(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn HostBackendDelegateObserver>) {
        self.base().remove_observer(observer);
    }
}
