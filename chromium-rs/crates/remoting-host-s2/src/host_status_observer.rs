// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_status_observer.h`, for the multi-process
//! build, which is the build on Linux.
//!
//! In that build `HostStatusObserver` is the Mojo interface, and its methods
//! are the ones that the C++ class overrides. The non-multi-process form, used
//! on other systems, is not ported.
//!

pub use chromium_mojom::remoting::host::mojom::remoting_host::HostStatusObserver;
