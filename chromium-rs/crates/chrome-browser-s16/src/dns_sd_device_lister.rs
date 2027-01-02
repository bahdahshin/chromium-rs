// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/mdns/dns_sd_device_lister.{h,cc}`.
//!
//! The lister is the delegate of the [`ServiceDiscoveryDeviceLister`]. The
//! C++ delegate is `this`, so the lister is in an [`Rc`], and the device lister
//! keeps a [`Weak`] to it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s6::service_discovery_client::{ServiceDescription, ServiceDiscoveryClient};

use crate::dns_sd_delegate::{DnsSdDelegate, DnsSdService};
use crate::service_discovery_device_lister::{
    ServiceDiscoveryDeviceLister, ServiceDiscoveryDeviceListerDelegate,
};

/// `FillServiceInfo`.
fn fill_service_info(service_description: &ServiceDescription) -> DnsSdService {
    let ip_address = if service_description.ip_address.is_valid() {
        service_description.ip_address.to_string()
    } else {
        String::new()
    };
    DnsSdService {
        service_name: service_description.service_name.clone(),
        service_host_port: service_description.address.clone(),
        ip_address,
        service_data: service_description.metadata.clone(),
    }
}

/// `DnsSdDeviceLister`.
pub struct DnsSdDeviceLister {
    /// The delegate to notify of changes to services.
    delegate: Weak<dyn DnsSdDelegate>,
    /// Created when `discover` is called.
    device_lister: RefCell<Option<Rc<ServiceDiscoveryDeviceLister>>>,
    /// The client and service type used to create `device_lister`.
    service_discovery_client: Rc<RefCell<dyn ServiceDiscoveryClient>>,
    service_type: String,
    /// The lister itself, as the delegate of `device_lister`.
    this: Weak<DnsSdDeviceLister>,
}

impl DnsSdDeviceLister {
    pub fn new(
        service_discovery_client: Rc<RefCell<dyn ServiceDiscoveryClient>>,
        delegate: Weak<dyn DnsSdDelegate>,
        service_type: &str,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            delegate,
            device_lister: RefCell::new(None),
            service_discovery_client,
            service_type: service_type.to_owned(),
            this: this.clone(),
        })
    }

    /// `Discover`: creates and starts the device lister if needed, then asks it
    /// for new devices.
    pub fn discover(&self) {
        let existing = self.device_lister.borrow().clone();
        let device_lister = match existing {
            Some(device_lister) => device_lister,
            None => {
                let delegate: Weak<dyn ServiceDiscoveryDeviceListerDelegate> = self.this.clone();
                let created = Rc::new(ServiceDiscoveryDeviceLister::create(
                    delegate,
                    Rc::clone(&self.service_discovery_client),
                    &self.service_type,
                ));
                *self.device_lister.borrow_mut() = Some(Rc::clone(&created));
                created.start();
                created
            }
        };
        device_lister.discover_new_devices();
    }

    /// `Reset`: drops the device lister.
    pub fn reset(&self) {
        let dropped = self.device_lister.borrow_mut().take();
        drop(dropped);
    }

    fn with_delegate(&self, call: impl FnOnce(&dyn DnsSdDelegate)) {
        if let Some(delegate) = self.delegate.upgrade() {
            call(delegate.as_ref());
        }
    }
}

impl ServiceDiscoveryDeviceListerDelegate for DnsSdDeviceLister {
    fn on_device_changed(
        &self,
        _service_type: &str,
        added: bool,
        service_description: &ServiceDescription,
    ) {
        let service = fill_service_info(service_description);
        // C++ passes device_lister_->service_type(), which is the service type
        // that the lister was created with.
        self.with_delegate(|delegate| {
            delegate.service_changed(&self.service_type, added, &service)
        });
    }

    fn on_device_removed(&self, service_type: &str, service_name: &str) {
        self.with_delegate(|delegate| delegate.service_removed(service_type, service_name));
    }

    fn on_device_cache_flushed(&self, _service_type: &str) {
        self.with_delegate(|delegate| delegate.services_flushed(&self.service_type));
        let device_lister = self.device_lister.borrow().clone();
        if let Some(device_lister) = device_lister {
            device_lister.discover_new_devices();
        }
    }

    fn on_permission_rejected(&self) {
        self.with_delegate(|delegate| delegate.services_permission_rejected());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_service_info_leaves_the_address_empty_when_invalid() {
        let description = ServiceDescription {
            service_name: "name".to_owned(),
            ..ServiceDescription::default()
        };
        let service = fill_service_info(&description);
        assert_eq!(service.service_name, "name");
        assert!(service.ip_address.is_empty());
        assert!(service.service_data.is_empty());
    }
}
