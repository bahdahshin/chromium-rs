// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/prefs/command_line_pref_store.h` and `.cc`.
//!
//! The C++ class derives from `ValueMapPrefStore`. Here it holds one, and it
//! implements the same traits by passing the calls on.
//!
//! The C++ keeps a raw pointer to the command line. Here the store shares it
//! through an `Rc`.

use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::{WriteablePrefStore, DEFAULT_PREF_WRITE_FLAGS};

use crate::value_map_pref_store::ValueMapPrefStore;

/// Maps a switch to a preference, as `SwitchToPreferenceMapEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchToPreferenceMapEntry {
    pub switch_name: &'static str,
    pub preference_path: &'static str,
}

/// Maps a switch to a boolean preference, as `BooleanSwitchToPreferenceMapEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BooleanSwitchToPreferenceMapEntry {
    pub switch_name: &'static str,
    pub preference_path: &'static str,
    pub set_value: bool,
}

/// A preference store that is filled from the switches of a command line.
pub struct CommandLinePrefStore {
    base: ValueMapPrefStore,
    command_line: Rc<CommandLine>,
}

impl CommandLinePrefStore {
    /// Creates a store that reads the switches of `command_line`.
    pub fn new(command_line: Rc<CommandLine>) -> Self {
        Self {
            base: ValueMapPrefStore::new(),
            command_line,
        }
    }

    /// Returns the command line.
    pub fn command_line(&self) -> &CommandLine {
        &self.command_line
    }

    /// `GetSwitchValueASCII`: the value of the switch, or the empty text when
    /// the value is not ASCII.
    fn switch_value_ascii(&self, name: &str) -> &str {
        let value = self.command_line.switch_value(name);
        if value.is_ascii() {
            value
        } else {
            ""
        }
    }

    /// Sets each preference whose switch is on the command line, to the value
    /// of the switch.
    pub fn apply_string_switches(&self, string_switch_map: &[SwitchToPreferenceMapEntry]) {
        for entry in string_switch_map {
            if self.command_line.has_switch(entry.switch_name) {
                let value = self.switch_value_ascii(entry.switch_name);
                self.set_value(
                    entry.preference_path,
                    Value::from(value),
                    DEFAULT_PREF_WRITE_FLAGS,
                );
            }
        }
    }

    /// Sets each preference whose switch is on the command line, to the value
    /// of the switch as a path. The path is kept as the text of the switch.
    pub fn apply_path_switches(&self, path_switch_map: &[SwitchToPreferenceMapEntry]) {
        for entry in path_switch_map {
            if self.command_line.has_switch(entry.switch_name) {
                let value = self.command_line.switch_value(entry.switch_name);
                self.set_value(
                    entry.preference_path,
                    Value::from(value),
                    DEFAULT_PREF_WRITE_FLAGS,
                );
            }
        }
    }

    /// Sets each integer preference whose switch is on the command line. A
    /// value that is not an integer is ignored, and logged in C++.
    pub fn apply_integer_switches(&self, integer_switch_map: &[SwitchToPreferenceMapEntry]) {
        for entry in integer_switch_map {
            if self.command_line.has_switch(entry.switch_name) {
                let str_value = self.switch_value_ascii(entry.switch_name);
                let Some(int_value) = string_to_int::<i32>(str_value) else {
                    continue;
                };
                self.set_value(
                    entry.preference_path,
                    Value::Int(int_value),
                    DEFAULT_PREF_WRITE_FLAGS,
                );
            }
        }
    }

    /// Sets each boolean preference whose switch is on the command line, to
    /// the value given in the entry.
    pub fn apply_boolean_switches(&self, boolean_switch_map: &[BooleanSwitchToPreferenceMapEntry]) {
        for entry in boolean_switch_map {
            if self.command_line.has_switch(entry.switch_name) {
                self.set_value(
                    entry.preference_path,
                    Value::Bool(entry.set_value),
                    DEFAULT_PREF_WRITE_FLAGS,
                );
            }
        }
    }
}

impl PrefStore for CommandLinePrefStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        self.base.get_value(key)
    }

    fn get_values(&self) -> Dict {
        self.base.get_values()
    }

    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.base.add_observer(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.base.remove_observer(observer);
    }

    fn has_observers(&self) -> bool {
        self.base.has_observers()
    }
}

impl WriteablePrefStore for CommandLinePrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.base.set_value(key, value, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        self.base.remove_value(key, flags);
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        self.base.get_mutable_value(key, visit)
    }

    fn report_value_changed(&self, key: &str, flags: u32) {
        self.base.report_value_changed(key, flags);
    }

    fn set_value_silently(&self, key: &str, value: Value, flags: u32) {
        self.base.set_value_silently(key, value, flags);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.base.remove_values_by_prefix_silently(prefix);
    }
}
