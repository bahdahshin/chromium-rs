// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/ipp_handler_map.h`.
//!
//! `GenerateHandlers` is declared here, but its definition is not in the
//! source tree, so it is not ported.

use services_on_device_model_s1::print_backend::AdvancedCapabilities;
use std::collections::BTreeMap;
use std::rc::Rc;

/// `printing::CupsOptionProvider`, a printer's options. The class is not
/// ported, and its methods are not in the crates, so it is an empty trait.
pub trait CupsOptionProvider {}

/// `printing::AttributeHandler`. The `RepeatingCallback` is an `Rc` here.
pub type AttributeHandler = Rc<dyn Fn(&dyn CupsOptionProvider, &str, &mut AdvancedCapabilities)>;

/// `printing::HandlerMap`, from attribute names to handlers.
pub type HandlerMap = BTreeMap<&'static str, AttributeHandler>;
