// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/public/web/web_embedded_worker.h`.
//!
//! `WebEmbeddedWorker::Create` is declared in the header and defined in
//! `web_embedded_worker_impl.cc`, which is in no slice, so it is not ported
//! here. The two pure virtual methods are the trait [`WebEmbeddedWorker`].
//!
//! The generated mojom interface bases, the worker start data and the
//! interface registry are in no crate. They are stand-ins in this file: the
//! interface bases are empty enums that only name the mojo interface, and the
//! start data and the registry are associated types of the trait.

use std::rc::Rc;

use third_party_blink_s2::cross_variant_mojo_util::{
    CrossVariantMojoReceiver, CrossVariantMojoRemote, EndpointHandle,
};
use third_party_blink_s5::blink_scheduler_single_thread_task_runner::SingleThreadTaskRunner;
use url_parse_s1::GURL;

/// Stand-in for the generated `mojom::ServiceWorkerInstalledScriptsManagerInterfaceBase`.
pub enum ServiceWorkerInstalledScriptsManagerInterfaceBase {}

/// Stand-in for the generated `mojom::ServiceWorkerInstalledScriptsManagerHostInterfaceBase`.
pub enum ServiceWorkerInstalledScriptsManagerHostInterfaceBase {}

/// Stand-in for the generated `mojom::WorkerContentSettingsProxyInterfaceBase`.
pub enum WorkerContentSettingsProxyInterfaceBase {}

/// Stand-in for the generated `mojom::CacheStorageInterfaceBase`.
pub enum CacheStorageInterfaceBase {}

/// Stand-in for the generated `mojom::BrowserInterfaceBrokerInterfaceBase`.
pub enum BrowserInterfaceBrokerInterfaceBase {}

/// Stand-in for the generated `mojom::ReportingObserverInterfaceBase`.
pub enum ReportingObserverInterfaceBase {}

/// `blink::WebServiceWorkerInstalledScriptsManagerParams`. The C++ default
/// constructor is deleted, so there is no `Default` here.
pub struct WebServiceWorkerInstalledScriptsManagerParams<H: EndpointHandle> {
    pub installed_scripts_urls: Vec<GURL>,
    pub manager_receiver:
        CrossVariantMojoReceiver<ServiceWorkerInstalledScriptsManagerInterfaceBase, H>,
    pub manager_host_remote:
        CrossVariantMojoRemote<ServiceWorkerInstalledScriptsManagerHostInterfaceBase, H>,
}

impl<H: EndpointHandle> WebServiceWorkerInstalledScriptsManagerParams<H> {
    /// The constructor of the C++ struct, with its three arguments in order.
    pub fn new(
        installed_scripts_urls: Vec<GURL>,
        manager_receiver: CrossVariantMojoReceiver<
            ServiceWorkerInstalledScriptsManagerInterfaceBase,
            H,
        >,
        manager_host_remote: CrossVariantMojoRemote<
            ServiceWorkerInstalledScriptsManagerHostInterfaceBase,
            H,
        >,
    ) -> Self {
        Self {
            installed_scripts_urls,
            manager_receiver,
            manager_host_remote,
        }
    }
}

/// `blink::WebEmbeddedWorker`: an interface to start and terminate an
/// embedded worker. The associated types stand for the types of the C++
/// declaration that no crate has: `Handle` is the endpoint handle of the
/// cross-variant wrappers, `StartData` is `WebEmbeddedWorkerStartData` and
/// `InterfaceRegistry` is `InterfaceRegistry`.
pub trait WebEmbeddedWorker {
    type Handle: EndpointHandle;
    type StartData;
    type InterfaceRegistry;

    /// `StartWorkerContext`: starts the worker thread and the global scope.
    #[allow(clippy::too_many_arguments)]
    fn start_worker_context(
        &mut self,
        start_data: Box<Self::StartData>,
        installed_scripts_manager_params: Option<
            Box<WebServiceWorkerInstalledScriptsManagerParams<Self::Handle>>,
        >,
        content_settings: CrossVariantMojoRemote<
            WorkerContentSettingsProxyInterfaceBase,
            Self::Handle,
        >,
        cache_storage: CrossVariantMojoRemote<CacheStorageInterfaceBase, Self::Handle>,
        browser_interface_broker: CrossVariantMojoRemote<
            BrowserInterfaceBrokerInterfaceBase,
            Self::Handle,
        >,
        interface_registry: Option<&mut Self::InterfaceRegistry>,
        initiator_thread_task_runner: Rc<dyn SingleThreadTaskRunner>,
        coep_reporting_observer: CrossVariantMojoReceiver<
            ReportingObserverInterfaceBase,
            Self::Handle,
        >,
        dip_reporting_observer: CrossVariantMojoReceiver<
            ReportingObserverInterfaceBase,
            Self::Handle,
        >,
    );

    /// `TerminateWorkerContext`: stops the worker thread and the global scope.
    fn terminate_worker_context(&mut self);
}
