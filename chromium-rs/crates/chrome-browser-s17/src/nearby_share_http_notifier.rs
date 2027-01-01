// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Passes the HTTP requests and responses of the Nearby Share clients to
//! observers (`NearbyShareHttpNotifier`).
//!
//! The protocol buffer types are not in the tree yet, so the notifier is
//! generic over them: `HttpMessages` names the six types.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// The six message types that the notifier passes on.
pub trait HttpMessages {
    type UpdateDeviceRequest;
    type UpdateDeviceResponse;
    type ListContactPeopleRequest;
    type ListContactPeopleResponse;
    type ListPublicCertificatesRequest;
    type ListPublicCertificatesResponse;
}

/// `NearbyShareHttpNotifier::Observer`. Called when an HTTP RPC is made, with
/// its request and response.
pub trait NearbyShareHttpNotifierObserver<M: HttpMessages> {
    fn on_update_device_request(&self, request: &M::UpdateDeviceRequest);
    fn on_update_device_response(&self, response: &M::UpdateDeviceResponse);
    fn on_list_contact_people_request(&self, request: &M::ListContactPeopleRequest);
    fn on_list_contact_people_response(&self, response: &M::ListContactPeopleResponse);
    fn on_list_public_certificates_request(&self, request: &M::ListPublicCertificatesRequest);
    fn on_list_public_certificates_response(&self, response: &M::ListPublicCertificatesResponse);
}

/// Sends the requests and responses to all observers. The observers are kept
/// as weak references, so an observer that is dropped is skipped.
pub struct NearbyShareHttpNotifier<M: HttpMessages> {
    observers: ObserverList<dyn NearbyShareHttpNotifierObserver<M>>,
}

impl<M: HttpMessages> Default for NearbyShareHttpNotifier<M> {
    fn default() -> Self {
        Self {
            observers: ObserverList::default(),
        }
    }
}

impl<M: HttpMessages> NearbyShareHttpNotifier<M> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_observer(&self, observer: &Rc<dyn NearbyShareHttpNotifierObserver<M>>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn NearbyShareHttpNotifierObserver<M>>) {
        self.observers.remove(observer);
    }

    /// Sends an UpdateDevice request to all observers.
    pub fn notify_of_update_device_request(&self, request: &M::UpdateDeviceRequest) {
        self.observers
            .notify(|observer| observer.on_update_device_request(request));
    }

    /// Sends an UpdateDevice response to all observers.
    pub fn notify_of_update_device_response(&self, response: &M::UpdateDeviceResponse) {
        self.observers
            .notify(|observer| observer.on_update_device_response(response));
    }

    /// Sends a ListContactPeople request to all observers.
    pub fn notify_of_list_contact_people_request(&self, request: &M::ListContactPeopleRequest) {
        self.observers
            .notify(|observer| observer.on_list_contact_people_request(request));
    }

    /// Sends a ListContactPeople response to all observers.
    pub fn notify_of_list_contact_people_response(&self, response: &M::ListContactPeopleResponse) {
        self.observers
            .notify(|observer| observer.on_list_contact_people_response(response));
    }

    /// Sends a ListPublicCertificates request to all observers.
    pub fn notify_of_list_public_certificates_request(
        &self,
        request: &M::ListPublicCertificatesRequest,
    ) {
        self.observers
            .notify(|observer| observer.on_list_public_certificates_request(request));
    }

    /// Sends a ListPublicCertificates response to all observers.
    pub fn notify_of_list_public_certificates_response(
        &self,
        response: &M::ListPublicCertificatesResponse,
    ) {
        self.observers
            .notify(|observer| observer.on_list_public_certificates_response(response));
    }
}
