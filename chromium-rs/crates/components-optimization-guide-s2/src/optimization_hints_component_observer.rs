// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/filters/optimization_hints_component_observer.h`.

use components_optimization_guide_s1::hints_component_info::HintsComponentInfo;

/// Interface for objects that wish to be notified of changes to the
/// Optimization Hints Component.
///
/// All calls are made on the UI thread in C++.
pub trait OptimizationHintsComponentObserver {
    /// Called when a new hints component is available for processing. The C++
    /// recommends that the processing happens on a background thread.
    fn on_hints_component_available(&mut self, info: &HintsComponentInfo);
}
