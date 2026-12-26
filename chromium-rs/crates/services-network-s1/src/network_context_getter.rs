// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/network_context_getter.h`.

use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use std::rc::Rc;

/// `NetworkContextGetter`: a callback that returns the `NetworkContext`, or
/// `None` where C++ returns a null pointer. C++ hands out a raw pointer that
/// the caller does not own, so this returns a shared handle.
pub type NetworkContextGetter = Rc<dyn Fn() -> Option<Rc<dyn NetworkContext>>>;
