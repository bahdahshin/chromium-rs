// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/http_server_properties_pref_delegate.{h,cc}`.
//!
//! The C++ class implements `net::HttpServerProperties::PrefDelegate`, whose
//! `GetServerProperties` returns a reference into the pref store. The pref
//! store returns owned values, so [`HttpServerPropertiesPrefDelegate::get_server_properties`]
//! returns a copy of the value. The trait itself is not implemented here: the
//! owner of `net-http-s3` implements it when it is needed.
//!
//! The C++ `PrefService::CommitPendingWrite` runs its callbacks on the current
//! sequence. Here the caller gives the [`TaskQueue`] for that, as the
//! `task_queue` argument.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::value::Dict;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::{PrefInitializationStatus, PrefService};

/// `kPrefPath`.
pub const PREF_PATH: &str = "net.http_server_properties";

/// `network::HttpServerPropertiesPrefDelegate`.
pub struct HttpServerPropertiesPrefDelegate {
    pref_service: Rc<PrefService>,
    // Kept so that the observers stay registered until the delegate is dropped.
    _pref_change_registrar: PrefChangeRegistrar,
}

impl HttpServerPropertiesPrefDelegate {
    /// `HttpServerPropertiesPrefDelegate(pref_service)`. The delegate must be
    /// dropped before the pref service, as in C++; here the `Rc` keeps the
    /// service alive, so the rule holds by construction.
    pub fn new(pref_service: Rc<PrefService>) -> Self {
        let pref_change_registrar = PrefChangeRegistrar::default();
        pref_change_registrar.init(&pref_service);
        Self {
            pref_service,
            _pref_change_registrar: pref_change_registrar,
        }
    }

    /// `RegisterPrefs`.
    pub fn register_prefs(pref_registry: &PrefRegistrySimple) {
        pref_registry.register_dictionary_pref(PREF_PATH, 0);
    }

    /// `GetServerProperties`: a copy of the value of the pref.
    pub fn get_server_properties(&self) -> Dict {
        self.pref_service.get_dict(PREF_PATH)
    }

    /// `SetServerProperties`. The callback runs when the write is committed,
    /// and only if one is given.
    pub fn set_server_properties(
        &self,
        dict: Dict,
        callback: Option<Box<dyn FnOnce()>>,
        task_queue: &TaskQueue,
    ) {
        self.pref_service.set_dict(PREF_PATH, dict);
        if let Some(callback) = callback {
            self.pref_service
                .commit_pending_write(Some(callback), None, task_queue);
        }
    }

    /// `WaitForPrefLoad`. If the prefs are still loading, the callback runs
    /// when they are loaded. Otherwise it runs later, as a task on
    /// `task_queue`.
    pub fn wait_for_pref_load(&self, callback: Box<dyn FnOnce()>, task_queue: &TaskQueue) {
        if self.pref_service.get_initialization_status() == PrefInitializationStatus::Waiting {
            self.pref_service
                .add_pref_init_observer(Box::new(move |_success: bool| callback()));
            return;
        }
        // The prefs have already loaded. The C++ posts the callback, so that
        // it does not run inside this call.
        task_queue.post(callback);
    }
}
