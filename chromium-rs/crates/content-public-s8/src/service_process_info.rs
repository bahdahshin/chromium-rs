// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/service_process_info.{h,cc}`: what is known
//! about a utility or service process.
//!
//! `base::Process` is a handle of the operating system, and no crate has it.
//! The class calls only `Duplicate`, so that is the trait `ProcessHandle`.
//! `Interface::Name_` is the name of a mojom interface, which is the trait
//! `ServiceInterface` here.

use url_s2::gurl::GURL;

/// `ServiceProcessIdTypeMarker`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServiceProcessIdTypeMarker;

/// `ServiceProcessId`: `base::IdType<ServiceProcessIdTypeMarker, uint64_t, 0u>`.
/// The value 0 is invalid.
pub type ServiceProcessId = u64;

/// The operations of `base::Process` that `ServiceProcessInfo` uses.
pub trait ProcessHandle: Sized {
    /// `base::Process::Duplicate`.
    fn duplicate(&self) -> Self;
}

/// A mojom interface, with the name that the generated code gives it
/// (`Interface::Name_`).
pub trait ServiceInterface {
    const NAME: &'static str;
}

/// `content::ServiceProcessInfo`.
#[derive(Debug)]
pub struct ServiceProcessInfo<P> {
    service_interface_name: String,
    site: Option<GURL>,
    service_process_id: ServiceProcessId,
    process: P,
    crashed_pre_ipc: Option<bool>,
}

impl<P: ProcessHandle> ServiceProcessInfo<P> {
    pub fn new(name: &str, site: Option<GURL>, id: ServiceProcessId, process: P) -> Self {
        Self {
            service_interface_name: name.to_owned(),
            site,
            service_process_id: id,
            process,
            crashed_pre_ipc: None,
        }
    }

    /// `IsService<Interface>`.
    pub fn is_service<I: ServiceInterface>(&self) -> bool {
        self.service_interface_name == I::NAME
    }

    /// `Duplicate`: a copy with a duplicate of the process handle. The value of
    /// `crashed_pre_ipc` is copied when it is set.
    pub fn duplicate(&self) -> Self {
        let mut info = Self::new(
            &self.service_interface_name,
            self.site.clone(),
            self.service_process_id,
            self.process.duplicate(),
        );
        if let Some(crashed) = self.crashed_pre_ipc {
            info.set_crashed_pre_ipc(crashed);
        }
        info
    }

    pub fn service_process_id(&self) -> ServiceProcessId {
        self.service_process_id
    }

    pub fn service_interface_name(&self) -> &str {
        &self.service_interface_name
    }

    pub fn site(&self) -> Option<&GURL> {
        self.site.as_ref()
    }

    pub fn get_process(&self) -> &P {
        &self.process
    }

    pub fn crashed_pre_ipc(&self) -> Option<bool> {
        self.crashed_pre_ipc
    }

    pub fn set_crashed_pre_ipc(&mut self, crashed_pre_ipc: bool) {
        self.crashed_pre_ipc = Some(crashed_pre_ipc);
    }
}
