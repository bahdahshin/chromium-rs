// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/network_context_factory.h`.

use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;

/// `NetworkContextFactory`: a callback that returns the `NetworkContext` to
/// use, or `None` where C++ returns a null pointer.
pub type NetworkContextFactory = Rc<dyn Fn() -> Option<Rc<dyn NetworkContext>>>;
