// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/system_settings_provider.{h,cc}`.
//!
//! The C++ class observes the `TimezoneSettings` singleton in `Init()`. The
//! Rust class has no singleton and does not register itself: the caller passes
//! the time zone settings to [`SystemSettingsProvider::new`] for the first
//! values, and forwards each change of the time zone to
//! [`SystemSettingsProvider::timezone_changed`] from its own
//! `TimezoneObserver`.

use chromeos_ash_s22::timezone_settings::{get_timezone_id, IcuTimeZone, TimezoneSettings};
use chromium_base::command_line::CommandLine;
use chromium_base::value::Value;

use ash_constants_s1::ash_switches::{
    is_fine_grained_time_zone_detection_enabled, is_per_user_timezone_enabled,
};

use crate::cros_settings_names::{
    K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED, K_PER_USER_TIMEZONE_ENABLED, K_SYSTEM_TIMEZONE,
};
use crate::cros_settings_provider::{
    CrosSettingsProvider, CrosSettingsProviderBase, NotifyObserversCallback, TrustedStatus,
};

/// `SystemSettingsProvider`: serves the settings that the system keeps, such
/// as the time zone.
pub struct SystemSettingsProvider {
    base: CrosSettingsProviderBase,
    /// `timezone_value_`: the ID of the time zone as a string value.
    timezone_value: Value,
    /// `per_user_timezone_enabled_value_`.
    per_user_timezone_enabled_value: Value,
    /// `fine_grained_time_zone_enabled_value_`.
    fine_grained_time_zone_enabled_value: Value,
}

impl SystemSettingsProvider {
    /// The default constructor of the C++ class: no notify callback.
    pub fn new(timezone: &dyn TimezoneSettings, command_line: &CommandLine) -> Self {
        Self::with_base(CrosSettingsProviderBase::new(None), timezone, command_line)
    }

    /// `SystemSettingsProvider(notify_cb)`.
    pub fn with_notify_callback(
        notify_cb: NotifyObserversCallback,
        timezone: &dyn TimezoneSettings,
        command_line: &CommandLine,
    ) -> Self {
        Self::with_base(
            CrosSettingsProviderBase::new(Some(notify_cb)),
            timezone,
            command_line,
        )
    }

    /// `Init()`, which both constructors of the C++ class run.
    fn with_base(
        base: CrosSettingsProviderBase,
        timezone: &dyn TimezoneSettings,
        command_line: &CommandLine,
    ) -> Self {
        let timezone_value = Value::String(utf16_to_utf8(&timezone.get_current_timezone_id()));
        Self {
            base,
            timezone_value,
            per_user_timezone_enabled_value: Value::Bool(is_per_user_timezone_enabled(
                command_line,
            )),
            fine_grained_time_zone_enabled_value: Value::Bool(
                is_fine_grained_time_zone_detection_enabled(command_line),
            ),
        }
    }

    /// `TimezoneChanged(timezone)`: stores the new time zone and notifies the
    /// observers of `kSystemTimezone`.
    pub fn timezone_changed(&mut self, timezone: &dyn IcuTimeZone) {
        self.timezone_value = Value::String(utf16_to_utf8(&get_timezone_id(timezone)));
        self.notify_observers(K_SYSTEM_TIMEZONE);
    }
}

/// `base::UTF16ToUTF8`: the text of a UTF-16 string. Unpaired surrogates become
/// U+FFFD, as in the C++ function.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

impl CrosSettingsProvider for SystemSettingsProvider {
    fn base(&self) -> &CrosSettingsProviderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut CrosSettingsProviderBase {
        &mut self.base
    }

    fn get(&self, path: &str) -> Option<&Value> {
        if path == K_SYSTEM_TIMEZONE {
            return Some(&self.timezone_value);
        }
        if path == K_PER_USER_TIMEZONE_ENABLED {
            return Some(&self.per_user_timezone_enabled_value);
        }
        if path == K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED {
            return Some(&self.fine_grained_time_zone_enabled_value);
        }
        None
    }

    /// The values of this provider are always trusted, so the callback is not
    /// used.
    fn prepare_trusted_values(
        &mut self,
        _callback: &mut Option<Box<dyn FnOnce()>>,
    ) -> TrustedStatus {
        TrustedStatus::Trusted
    }

    fn handles_setting(&self, path: &str) -> bool {
        path == K_SYSTEM_TIMEZONE
            || path == K_PER_USER_TIMEZONE_ENABLED
            || path == K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A time zone with the ID that it is given.
    struct FakeZone(String);

    impl IcuTimeZone for FakeZone {
        fn get_id(&self) -> String {
            self.0.clone()
        }

        fn get_canonical_id(&self, id: &str) -> Result<String, i32> {
            Ok(id.to_owned())
        }

        fn equals(&self, other: &dyn IcuTimeZone) -> bool {
            self.0 == other.get_id()
        }

        fn has_same_rules(&self, other: &dyn IcuTimeZone) -> bool {
            self.equals(other)
        }
    }

    /// The time zone settings of a test: one current zone, which can change.
    struct FakeTimezoneSettings {
        zone: FakeZone,
    }

    impl TimezoneSettings for FakeTimezoneSettings {
        fn get_timezone(&self) -> &dyn IcuTimeZone {
            &self.zone
        }

        fn set_timezone(&mut self, timezone: &dyn IcuTimeZone) {
            self.zone = FakeZone(timezone.get_id());
        }

        fn set_timezone_from_id(&mut self, timezone_id: &[u16]) {
            self.zone = FakeZone(String::from_utf16_lossy(timezone_id));
        }

        fn add_observer(
            &self,
            _observer: &Rc<dyn chromeos_ash_s22::timezone_settings::TimezoneObserver>,
        ) {
        }

        fn remove_observer(
            &self,
            _observer: &Rc<dyn chromeos_ash_s22::timezone_settings::TimezoneObserver>,
        ) {
        }

        fn get_timezone_list(&self) -> &[Box<dyn IcuTimeZone>] {
            &[]
        }
    }

    fn settings(id: &str) -> FakeTimezoneSettings {
        FakeTimezoneSettings {
            zone: FakeZone(id.to_owned()),
        }
    }

    #[test]
    fn initial_values_come_from_timezone_and_switches() {
        let command_line = CommandLine::from_argv(["chrome"]);
        let provider = SystemSettingsProvider::new(&settings("Europe/Paris"), &command_line);
        assert_eq!(
            provider.get(K_SYSTEM_TIMEZONE),
            Some(&Value::String("Europe/Paris".to_owned()))
        );
        assert_eq!(
            provider.get(K_PER_USER_TIMEZONE_ENABLED),
            Some(&Value::Bool(is_per_user_timezone_enabled(&command_line)))
        );
        assert_eq!(
            provider.get(K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED),
            Some(&Value::Bool(is_fine_grained_time_zone_detection_enabled(
                &command_line
            )))
        );
    }

    #[test]
    fn handles_only_its_three_settings() {
        let command_line = CommandLine::from_argv(["chrome"]);
        let provider = SystemSettingsProvider::new(&settings("UTC"), &command_line);
        assert!(provider.handles_setting(K_SYSTEM_TIMEZONE));
        assert!(provider.handles_setting(K_PER_USER_TIMEZONE_ENABLED));
        assert!(provider.handles_setting(K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED));
        assert!(!provider.handles_setting("cros.accounts.users"));
        assert!(provider.get("cros.accounts.users").is_none());
    }

    #[test]
    fn prepare_trusted_values_is_always_trusted() {
        let command_line = CommandLine::from_argv(["chrome"]);
        let mut provider = SystemSettingsProvider::new(&settings("UTC"), &command_line);
        let mut callback: Option<Box<dyn FnOnce()>> = None;
        assert_eq!(
            provider.prepare_trusted_values(&mut callback),
            TrustedStatus::Trusted
        );
        assert!(callback.is_none());
    }

    #[test]
    fn timezone_change_updates_value_and_notifies() {
        let command_line = CommandLine::from_argv(["chrome"]);
        let notified = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&notified);
        let mut provider = SystemSettingsProvider::with_notify_callback(
            Rc::new(move |path: &str| sink.borrow_mut().push(path.to_owned())),
            &settings("UTC"),
            &command_line,
        );
        provider.timezone_changed(&FakeZone("Asia/Tokyo".to_owned()));
        assert_eq!(
            provider.get(K_SYSTEM_TIMEZONE),
            Some(&Value::String("Asia/Tokyo".to_owned()))
        );
        assert_eq!(*notified.borrow(), [K_SYSTEM_TIMEZONE.to_owned()]);
    }

    #[test]
    fn utf16_ids_convert_with_replacement() {
        assert_eq!(utf16_to_utf8(&[0x41, 0xD800]), "A\u{FFFD}");
    }
}
