// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/scoped_timezone_settings.{h,cc}`.
//!
//! The C++ class uses the global `TimezoneSettings::GetInstance()`. Here the
//! settings are passed in, and the class keeps a shared handle to them.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s22::timezone_settings::TimezoneSettings;

thread_local! {
    /// The settings that `TimezoneSettings::GetInstance()` returns on this
    /// thread.
    static TIMEZONE_SETTINGS_INSTANCE: RefCell<Option<Rc<RefCell<dyn TimezoneSettings>>>> =
        const { RefCell::new(None) };
}

/// `TimezoneSettings::GetInstance()`: the settings of this thread, or `None`
/// when none was set with [`set_timezone_settings_instance`].
pub fn get_timezone_settings_instance() -> Option<Rc<RefCell<dyn TimezoneSettings>>> {
    TIMEZONE_SETTINGS_INSTANCE.with(|instance| instance.borrow().clone())
}

/// Sets the settings that [`get_timezone_settings_instance`] returns on this
/// thread. Returns the settings that were set before.
pub fn set_timezone_settings_instance(
    settings: Option<Rc<RefCell<dyn TimezoneSettings>>>,
) -> Option<Rc<RefCell<dyn TimezoneSettings>>> {
    TIMEZONE_SETTINGS_INSTANCE
        .with(|instance| std::mem::replace(&mut *instance.borrow_mut(), settings))
}

/// `ash::system::ScopedTimezoneSettings`: saves the time zone when it is made,
/// and restores it when it is dropped.
pub struct ScopedTimezoneSettings {
    settings: Rc<RefCell<dyn TimezoneSettings>>,
    /// `original_timezone_id_`, in UTF-16 units.
    original_timezone_id: Vec<u16>,
}

impl ScopedTimezoneSettings {
    /// The constructor: keeps the current time zone.
    pub fn new(settings: Rc<RefCell<dyn TimezoneSettings>>) -> Self {
        let original_timezone_id = settings.borrow().get_current_timezone_id();
        Self {
            settings,
            original_timezone_id,
        }
    }

    /// The parameterless constructor: keeps the time zone of the settings from
    /// [`get_timezone_settings_instance`]. Returns `None` when there are none.
    pub fn from_instance() -> Option<Self> {
        get_timezone_settings_instance().map(Self::new)
    }

    /// The constructor that also sets `new_timezone_id`.
    pub fn with_timezone_id(
        settings: Rc<RefCell<dyn TimezoneSettings>>,
        new_timezone_id: &[u16],
    ) -> Self {
        let scoped = Self::new(settings);
        scoped.set_timezone_from_id(new_timezone_id);
        scoped
    }

    /// `GetCurrentTimezoneID`.
    pub fn get_current_timezone_id(&self) -> Vec<u16> {
        self.settings.borrow().get_current_timezone_id()
    }

    /// `SetTimezoneFromID`.
    pub fn set_timezone_from_id(&self, new_timezone_id: &[u16]) {
        self.settings
            .borrow_mut()
            .set_timezone_from_id(new_timezone_id);
    }
}

impl Drop for ScopedTimezoneSettings {
    /// Restores the time zone that was current when this was made.
    fn drop(&mut self) {
        self.settings
            .borrow_mut()
            .set_timezone_from_id(&self.original_timezone_id);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromeos_ash_s22::timezone_settings::{
        IcuTimeZone, TimeZoneFactory, TimezoneSettings, TimezoneSettingsStubImpl,
    };

    use super::*;

    /// A time zone that is known by its ID.
    struct FakeZone {
        id: String,
    }

    impl IcuTimeZone for FakeZone {
        fn get_id(&self) -> String {
            self.id.clone()
        }

        fn get_canonical_id(&self, id: &str) -> Result<String, i32> {
            if id == self.id {
                Ok(id.to_owned())
            } else {
                Err(1)
            }
        }

        fn equals(&self, other: &dyn IcuTimeZone) -> bool {
            other.get_id() == self.id
        }

        fn has_same_rules(&self, other: &dyn IcuTimeZone) -> bool {
            other.get_id() == self.id
        }
    }

    /// The time zones of the process: the default is `America/Los_Angeles`.
    struct FakeFactory;

    impl TimeZoneFactory for FakeFactory {
        fn create_time_zone(&self, id: &str) -> Box<dyn IcuTimeZone> {
            Box::new(FakeZone { id: id.to_owned() })
        }

        fn create_default(&self) -> Box<dyn IcuTimeZone> {
            self.create_time_zone("America/Los_Angeles")
        }

        fn clone_time_zone(&self, zone: &dyn IcuTimeZone) -> Box<dyn IcuTimeZone> {
            self.create_time_zone(&zone.get_id())
        }

        fn set_default(&self, _zone: &dyn IcuTimeZone) {}
    }

    /// The settings of the test, installed as the instance of this thread.
    fn install_settings() -> Rc<RefCell<dyn TimezoneSettings>> {
        let settings: Rc<RefCell<dyn TimezoneSettings>> = Rc::new(RefCell::new(
            TimezoneSettingsStubImpl::new(Box::new(FakeFactory)),
        ));
        set_timezone_settings_instance(Some(settings.clone()));
        settings
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn current_id(settings: &Rc<RefCell<dyn TimezoneSettings>>) -> Vec<u16> {
        settings.borrow().get_current_timezone_id()
    }

    #[test]
    fn creates_instance_via_parameterless_constructor() {
        let settings = install_settings();
        let original_timezone = current_id(&settings);

        // Parameterless constructor, timezone stays the same.
        let scoped_timezone_settings =
            ScopedTimezoneSettings::from_instance().expect("settings are installed");
        assert_eq!(current_id(&settings), original_timezone);
        assert_eq!(
            current_id(&settings),
            scoped_timezone_settings.get_current_timezone_id()
        );

        // Updates via `SetTimezoneFromID`.
        scoped_timezone_settings.set_timezone_from_id(&utf16("GMT+01:00"));
        assert_eq!(current_id(&settings), utf16("GMT+01:00"));
        assert_eq!(
            current_id(&settings),
            scoped_timezone_settings.get_current_timezone_id()
        );

        // Resets the timezone back in the destructor.
        drop(scoped_timezone_settings);
        assert_eq!(current_id(&settings), original_timezone);
        set_timezone_settings_instance(None);
    }

    #[test]
    fn creates_instance_via_parameterized_constructor() {
        let settings = install_settings();
        let original_timezone = current_id(&settings);

        // Sets a new timezone in the constructor.
        let scoped_timezone_settings =
            ScopedTimezoneSettings::with_timezone_id(settings.clone(), &utf16("Atlantic/Azores"));
        assert_eq!(current_id(&settings), utf16("Atlantic/Azores"));
        assert_eq!(
            current_id(&settings),
            scoped_timezone_settings.get_current_timezone_id()
        );

        // Also updates via `SetTimezoneFromID`.
        scoped_timezone_settings.set_timezone_from_id(&utf16("GMT+01:00"));
        assert_eq!(current_id(&settings), utf16("GMT+01:00"));
        assert_eq!(
            current_id(&settings),
            scoped_timezone_settings.get_current_timezone_id()
        );

        // Resets the timezone back in the destructor.
        drop(scoped_timezone_settings);
        assert_eq!(current_id(&settings), original_timezone);
        set_timezone_settings_instance(None);
    }

    #[test]
    fn no_instance_gives_no_scoped_settings() {
        set_timezone_settings_instance(None);
        assert!(ScopedTimezoneSettings::from_instance().is_none());
    }
}
