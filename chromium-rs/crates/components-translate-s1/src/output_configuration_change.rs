// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/wayland/output_configuration_change.h` and `.cc`.
//!
//! The C++ `WaylandDisplayOutput` is not in any crate yet, so the lists are
//! generic over the output type `O`. The C++ `raw_ptr` lists hold references
//! that the caller owns, so they are `&'a O`.

/// `exo::wayland::WaylandOutputList`.
pub type WaylandOutputList<'a, O> = Vec<&'a O>;

/// `exo::wayland::WaylandOutputChangedList`: each output with its new value.
pub type WaylandOutputChangedList<'a, O> = Vec<(&'a O, u32)>;

/// `exo::wayland::OutputConfigurationChange`.
#[derive(Debug)]
pub struct OutputConfigurationChange<'a, O> {
    /// New outputs for user-visible displays added to the system.
    pub added_outputs: WaylandOutputList<'a, O>,
    /// Outputs for displays removed from the system's configuration.
    pub removed_outputs: WaylandOutputList<'a, O>,
    /// Existing outputs updated to reflect updated display metrics.
    pub changed_outputs: WaylandOutputChangedList<'a, O>,
}

impl<O> Default for OutputConfigurationChange<'_, O> {
    fn default() -> Self {
        Self {
            added_outputs: Vec::new(),
            removed_outputs: Vec::new(),
            changed_outputs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_changes() {
        let change: OutputConfigurationChange<'_, u8> = OutputConfigurationChange::default();
        assert!(change.added_outputs.is_empty());
        assert!(change.removed_outputs.is_empty());
        assert!(change.changed_outputs.is_empty());
    }

    #[test]
    fn lists_hold_the_outputs_they_were_given() {
        let output = 5u8;
        let mut change = OutputConfigurationChange::default();
        change.added_outputs.push(&output);
        change.changed_outputs.push((&output, 2));
        assert_eq!(change.added_outputs.len(), 1);
        assert_eq!(change.changed_outputs[0].1, 2);
        assert!(std::ptr::eq(change.changed_outputs[0].0, &output));
    }
}
