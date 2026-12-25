// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's services/service_manager/public/cpp.
//!
//! Covered C++ files (the pairs of .h and .cc with the same name are one module):
//! - bind_source_info.cc, bind_source_info.h, bind_source_info_mojom_traits.h
//! - binder_registry.h, connect.h, connector.cc, connector.h
//! - constants.cc, constants.h, export.h, types_export.h
//! - identity.cc, identity.h, identity_mojom_traits.cc, identity_mojom_traits.h
//! - interface_binder.h, interface_provider.cc, interface_provider.h
//! - interface_provider_spec.cc, interface_provider_spec.h
//! - interface_provider_spec_mojom_traits.h, local_interface_provider.h
//! - manifest.cc, manifest.h, manifest_builder.cc, manifest_builder.h
//! - service.cc, service.h, service_context_ref.h, service_filter.cc,
//!   service_filter.h, service_filter_mojom_traits.cc, service_filter_mojom_traits.h
//! - service_keepalive.cc, service_keepalive.h, service_receiver.cc, service_receiver.h
//! - standalone_connector_impl.cc, standalone_connector_impl.h
//!
//! Tests covered: manifest_unittest.cc and standalone_connector_impl_unittest.cc,
//! as unit tests in the modules manifest and standalone_connector_impl.
//!
//! ## Not ported
//!
//! - Service::RunUntilTermination: it blocks in a RunLoop until the service
//!   quits. chromium-base has a TaskQueue that runs until idle, and no blocking
//!   run loop, so it is missing.
//! - The export macros (export.h, types_export.h) only set symbol visibility.
//!   Rust has no such thing, so there is no code for them.
//!
//! ## Tests not ported
//!
//! - None. Both unit test files are ported.
//!
//! ## Differences from the C++
//!
//! - base::Token is the mojo Token struct from chromium-mojom, with helpers in
//!   stand_ins. Its ToString is the 32 hex digits of high then low.
//! - Mojo pipes are typed in chromium-mojom, but the generated mojom traits pass
//!   a numbered bindings::Handle. stand_ins keeps a per-thread table that turns an
//!   erased pipe end into a Handle and back. A Handle that is never taken keeps its
//!   pipe alive.
//! - Interface names (Interface::Name_ in C++) are the InterfaceName trait, which
//!   the generated code does not provide.
//! - Callbacks that C++ takes as objects are Rc<dyn Fn> or Box<dyn FnOnce>. A
//!   receiver set holds its target in an Rc, so the StandaloneConnectorImpl
//!   delegate is shared with Rc and not borrowed.
//! - A typed receiver of the wrong interface is dropped, which closes the pipe.
//!   C++ would bind it to the wrong interface.
//! - DCHECK and NOTREACHED are not ported. A LOG(ERROR) is written with eprintln.
//! - Weak pointers (GetWeakPtr) are Rc weak references. The object is therefore
//!   held in an Rc where the C++ takes its address.
//! - Messages that fail to read (Identity::Read and similar) are rejected by
//!   returning None. The C++ closes the pipe.

pub mod bind_source_info;
pub mod bind_source_info_mojom_traits;
pub mod binder_registry;
pub mod connect;
pub mod connector;
pub mod constants;
pub mod identity;
pub mod identity_mojom_traits;
pub mod interface_binder;
pub mod interface_provider;
pub mod interface_provider_spec;
pub mod interface_provider_spec_mojom_traits;
pub mod local_interface_provider;
pub mod manifest;
pub mod manifest_builder;
pub mod service;
pub mod service_context_ref;
pub mod service_filter;
pub mod service_filter_mojom_traits;
pub mod service_keepalive;
pub mod service_receiver;
pub mod stand_ins;
pub mod standalone_connector_impl;
