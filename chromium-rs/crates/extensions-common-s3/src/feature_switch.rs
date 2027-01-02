// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/feature_switch.{h,cc}`.
//!
//! The C++ singletons of `FeatureSwitch` are kept in [`CommonSwitches`], which
//! the caller holds, instead of in a global. The command line is a parameter
//! of each switch, where the C++ reads `base::CommandLine::ForCurrentProcess()`.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::trim_ascii_whitespace;
use extensions_common_s1::switches;
use std::cell::Cell;

/// `FeatureSwitch::DefaultValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultValue {
    DefaultEnabled,
    DefaultDisabled,
}

/// `FeatureSwitch::OverrideValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideValue {
    /// `OVERRIDE_NONE`: the switch decides.
    None,
    /// `OVERRIDE_ENABLED`.
    Enabled,
    /// `OVERRIDE_DISABLED`.
    Disabled,
}

/// A switch that can turn a feature on or off. Typically controlled via
/// command-line switches but can be overridden, e.g., for testing.
///
/// A note about priority:
/// 1. If an override is present, the override state will be used.
/// 2. If there is no switch name, the default value will be used.
/// 3. If there is a switch name, and the switch is present in the command line,
///    the command line value will be used.
/// 4. Otherwise, the default value is used.
#[derive(Debug)]
pub struct FeatureSwitch<'a> {
    command_line: &'a CommandLine,
    switch_name: Option<&'static str>,
    default_value: bool,
    override_value: Cell<OverrideValue>,
    cached_value: Cell<Option<bool>>,
}

/// `FeatureSwitch::ScopedOverride`: a temporary override of a switch. The
/// previous override is put back when it is dropped.
#[derive(Debug)]
pub struct ScopedOverride<'f, 'a> {
    feature: &'f FeatureSwitch<'a>,
    previous_value: OverrideValue,
}

impl<'f, 'a> ScopedOverride<'f, 'a> {
    /// `ScopedOverride(feature, override_value)`.
    pub fn new(feature: &'f FeatureSwitch<'a>, override_value: bool) -> Self {
        let previous_value = feature.get_override_value();
        feature.set_override_value(if override_value {
            OverrideValue::Enabled
        } else {
            OverrideValue::Disabled
        });
        Self {
            feature,
            previous_value,
        }
    }
}

impl Drop for ScopedOverride<'_, '_> {
    /// `~ScopedOverride()`.
    fn drop(&mut self) {
        self.feature.set_override_value(self.previous_value);
    }
}

impl<'a> FeatureSwitch<'a> {
    /// `FeatureSwitch(command_line, switch_name, default_value)`.
    ///
    /// `switch_name` can be `None`, in which case the feature is controlled
    /// solely by the default and override values.
    pub fn new(
        command_line: &'a CommandLine,
        switch_name: Option<&'static str>,
        default_value: DefaultValue,
    ) -> Self {
        Self {
            command_line,
            switch_name,
            default_value: default_value == DefaultValue::DefaultEnabled,
            override_value: Cell::new(OverrideValue::None),
            cached_value: Cell::new(None),
        }
    }

    /// `SetOverrideValue(value)`. Consider using [`ScopedOverride`] instead.
    pub fn set_override_value(&self, value: OverrideValue) {
        self.override_value.set(value);
    }

    /// `GetOverrideValue()`.
    pub fn get_override_value(&self) -> OverrideValue {
        self.override_value.get()
    }

    /// `HasValue()`: true if an override or a command-line switch sets the
    /// feature.
    ///
    /// # Panics
    ///
    /// Panics if the switch name is `None`, which the C++ passes to
    /// `HasSwitch()` as a null pointer.
    pub fn has_value(&self) -> bool {
        let name = self.switch_name.expect("HasValue() needs a switch name");
        self.override_value.get() != OverrideValue::None
            || self.command_line.has_switch(name)
            || self.command_line.has_switch(&self.get_legacy_enable_flag())
            || self
                .command_line
                .has_switch(&self.get_legacy_disable_flag())
    }

    /// `IsEnabled()`. The command line is read once, and the value is kept.
    pub fn is_enabled(&self) -> bool {
        if self.override_value.get() != OverrideValue::None {
            return self.override_value.get() == OverrideValue::Enabled;
        }
        match self.cached_value.get() {
            Some(value) => value,
            None => {
                let value = self.compute_value();
                self.cached_value.set(Some(value));
                value
            }
        }
    }

    /// `ComputeValue()`.
    fn compute_value(&self) -> bool {
        let Some(switch_name) = self.switch_name else {
            return self.default_value;
        };
        let temp = self.command_line.switch_value(switch_name);
        let switch_value = trim_ascii_whitespace(temp);
        if switch_value == "1" {
            return true;
        }
        if switch_value == "0" {
            return false;
        }
        if self.command_line.has_switch(&self.get_legacy_enable_flag()) {
            return true;
        }
        if self
            .command_line
            .has_switch(&self.get_legacy_disable_flag())
        {
            return false;
        }
        self.default_value
    }

    /// `GetLegacyEnableFlag()`: `enable-` and the switch name.
    ///
    /// # Panics
    ///
    /// Panics if the switch name is `None`, as the C++ `DCHECK` says.
    fn get_legacy_enable_flag(&self) -> String {
        format!("enable-{}", self.switch_name.expect("needs a switch name"))
    }

    /// `GetLegacyDisableFlag()`: `disable-` and the switch name.
    ///
    /// # Panics
    ///
    /// Panics if the switch name is `None`, as the C++ `DCHECK` says.
    fn get_legacy_disable_flag(&self) -> String {
        format!("disable-{}", self.switch_name.expect("needs a switch name"))
    }
}

/// The switches of `extensions/common/feature_switch.cc`, which the C++ keeps
/// as singletons.
#[derive(Debug)]
pub struct CommonSwitches<'a> {
    prompt_for_external_extensions: FeatureSwitch<'a>,
    embedded_extension_options: FeatureSwitch<'a>,
    trace_app_source: FeatureSwitch<'a>,
}

impl<'a> CommonSwitches<'a> {
    /// `CommonSwitches()`. The Linux defaults are used: the prompt for external
    /// extensions is disabled by default, and so is the embedded extension
    /// options switch, while the trace switch is enabled.
    pub fn new(command_line: &'a CommandLine) -> Self {
        Self {
            // Intentionally no flag since turning this off outside of tests
            // is a security risk.
            prompt_for_external_extensions: FeatureSwitch::new(
                command_line,
                None,
                // Prompts by default on Windows and macOS only.
                if cfg!(any(windows, target_os = "macos")) {
                    DefaultValue::DefaultEnabled
                } else {
                    DefaultValue::DefaultDisabled
                },
            ),
            embedded_extension_options: FeatureSwitch::new(
                command_line,
                Some(switches::EMBEDDED_EXTENSION_OPTIONS),
                DefaultValue::DefaultDisabled,
            ),
            trace_app_source: FeatureSwitch::new(
                command_line,
                Some(switches::TRACE_APP_SOURCE),
                DefaultValue::DefaultEnabled,
            ),
        }
    }

    /// `FeatureSwitch::prompt_for_external_extensions()`: should the user be
    /// asked before external extensions are installed? The default is no on
    /// Linux.
    pub fn prompt_for_external_extensions(&self) -> &FeatureSwitch<'a> {
        &self.prompt_for_external_extensions
    }

    /// `FeatureSwitch::embedded_extension_options()`.
    pub fn embedded_extension_options(&self) -> &FeatureSwitch<'a> {
        &self.embedded_extension_options
    }

    /// `FeatureSwitch::trace_app_source()`.
    pub fn trace_app_source(&self) -> &FeatureSwitch<'a> {
        &self.trace_app_source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWITCH_NAME: &str = "test-switch";

    fn line_with(value: Option<&str>) -> CommandLine {
        let mut line = CommandLine::default();
        if let Some(value) = value {
            line.append_switch(SWITCH_NAME, value);
        }
        line
    }

    fn disabled_feature(line: &CommandLine) -> FeatureSwitch<'_> {
        FeatureSwitch::new(line, Some(SWITCH_NAME), DefaultValue::DefaultDisabled)
    }

    fn enabled_feature(line: &CommandLine) -> FeatureSwitch<'_> {
        FeatureSwitch::new(line, Some(SWITCH_NAME), DefaultValue::DefaultEnabled)
    }

    #[test]
    fn disabled_no_switch_value() {
        let line = line_with(None);
        assert!(!disabled_feature(&line).is_enabled());
    }

    #[test]
    fn disabled_false_switch_value() {
        let line = line_with(Some("0"));
        assert!(!disabled_feature(&line).is_enabled());
    }

    #[test]
    fn disabled_gibberish_switch_value() {
        let line = line_with(Some("monkey"));
        assert!(!disabled_feature(&line).is_enabled());
    }

    #[test]
    fn disabled_override() {
        let line = line_with(None);
        let feature = disabled_feature(&line);
        {
            let _override = ScopedOverride::new(&feature, false);
            assert!(!feature.is_enabled());
        }
        assert!(!feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, true);
            assert!(feature.is_enabled());
        }
        assert!(!feature.is_enabled());
    }

    #[test]
    fn disabled_true_switch_value() {
        let line = line_with(Some("1"));
        let feature = disabled_feature(&line);
        assert!(feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, false);
            assert!(!feature.is_enabled());
        }
        assert!(feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, true);
            assert!(feature.is_enabled());
        }
        assert!(feature.is_enabled());
    }

    #[test]
    fn disabled_trim_switch_value() {
        let line = line_with(Some(" \t  1\n  "));
        assert!(disabled_feature(&line).is_enabled());
    }

    #[test]
    fn enabled_no_switch_value() {
        let line = line_with(None);
        assert!(enabled_feature(&line).is_enabled());
    }

    #[test]
    fn enabled_true_switch_value() {
        let line = line_with(Some("1"));
        assert!(enabled_feature(&line).is_enabled());
    }

    #[test]
    fn enabled_gibberish_switch_value() {
        let line = line_with(Some("monkey"));
        assert!(enabled_feature(&line).is_enabled());
    }

    #[test]
    fn enabled_override() {
        let line = line_with(None);
        let feature = enabled_feature(&line);
        {
            let _override = ScopedOverride::new(&feature, true);
            assert!(feature.is_enabled());
        }
        assert!(feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, false);
            assert!(!feature.is_enabled());
        }
        assert!(feature.is_enabled());
    }

    #[test]
    fn enabled_false_switch_value() {
        let line = line_with(Some("0"));
        let feature = enabled_feature(&line);
        assert!(!feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, true);
            assert!(feature.is_enabled());
        }
        assert!(!feature.is_enabled());
        {
            let _override = ScopedOverride::new(&feature, false);
            assert!(!feature.is_enabled());
        }
        assert!(!feature.is_enabled());
    }

    #[test]
    fn enabled_trim_switch_value() {
        let line = line_with(Some("\t\t 0 \n"));
        assert!(!enabled_feature(&line).is_enabled());
    }

    #[test]
    fn legacy_enable_and_disable_flags() {
        let mut line = CommandLine::default();
        line.append_switch("enable-test-switch", "");
        assert!(disabled_feature(&line).is_enabled());

        let mut line = CommandLine::default();
        line.append_switch("disable-test-switch", "");
        assert!(!enabled_feature(&line).is_enabled());
    }

    #[test]
    fn has_value_sees_switches_and_overrides() {
        let line = line_with(None);
        let feature = disabled_feature(&line);
        assert!(!feature.has_value());
        feature.set_override_value(OverrideValue::Disabled);
        assert!(feature.has_value());

        let line = line_with(Some("0"));
        assert!(disabled_feature(&line).has_value());
        let mut line = CommandLine::default();
        line.append_switch("enable-test-switch", "");
        assert!(disabled_feature(&line).has_value());
        let mut line = CommandLine::default();
        line.append_switch("disable-test-switch", "");
        assert!(disabled_feature(&line).has_value());
    }

    #[test]
    fn common_switch_defaults() {
        let line = CommandLine::default();
        let switches = CommonSwitches::new(&line);
        assert!(!switches.prompt_for_external_extensions().is_enabled());
        assert!(!switches.embedded_extension_options().is_enabled());
        assert!(switches.trace_app_source().is_enabled());
    }

    #[test]
    fn common_switch_values_come_from_the_command_line() {
        let mut line = CommandLine::default();
        line.append_switch(switches::EMBEDDED_EXTENSION_OPTIONS, "1");
        line.append_switch(switches::TRACE_APP_SOURCE, "0");
        let switches = CommonSwitches::new(&line);
        assert!(switches.embedded_extension_options().is_enabled());
        assert!(!switches.trace_app_source().is_enabled());
    }
}
