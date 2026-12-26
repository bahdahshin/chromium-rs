// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/service_manager/public/cpp/service_executable/service_main.h`.
//!
//! The header only declares `ServiceMain`. Service executables that link the
//! `main` target implement it as their entry point, so the port is the type of
//! that function, and no body. The receiver is a `service_manager::mojom::Service`
//! pending receiver.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::service_manager::public::mojom::service::Service;

/// The type of `ServiceMain(mojo::PendingReceiver<service_manager::mojom::Service>)`.
/// An executable provides a function of this type.
pub type ServiceMainFn = fn(PendingReceiver<dyn Service>);
