// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/timezone_settings.{h,cc}`.
//!
//! ICU is not a crate of this tree. The calls the C++ makes on `icu::TimeZone`
//! are the trait [`IcuTimeZone`] (from `chromeos-ash-s21`), and the factory
//! [`TimeZoneFactory`], which the caller implements. The file system calls on
//! `/var/lib/timezone` are the trait [`TimezoneFileSystem`].
//!
//! The C++ singletons (`GetInstance`) are not process-wide objects here: the
//! caller creates one object with [`get_instance`] and keeps it.

use std::rc::Rc;

use chromeos_ash_s21::timezone_settings_helper::get_known_timezone_or_null;
pub use chromeos_ash_s21::timezone_settings_helper::IcuTimeZone;
use chromium_base::observers::ObserverList;

/// `ash::system::kUTCTimezoneName`: the canonical name of the UTC time zone.
pub const UTC_TIMEZONE_NAME: &str = "Etc/GMT";

/// The symbolic link that names the time zone of the system.
const TIMEZONE_SYMLINK: &str = "/var/lib/timezone/localtime";
/// The link that is created first and then moved over `TIMEZONE_SYMLINK`.
const TIMEZONE_SYMLINK2: &str = "/var/lib/timezone/localtime2";
/// The directory of all time zone files: the file of "US/Pacific" is
/// `/usr/share/zoneinfo/US/Pacific`.
const TIMEZONE_FILES_DIR: &str = "/usr/share/zoneinfo/";
/// The time zone that is used when the system link cannot be read.
const FALLBACK_TIME_ZONE_ID: &str = "America/Los_Angeles";
/// The size of the buffer of `readlink`, which holds one byte less of target.
const READLINK_BUFFER_SIZE: usize = 256;

/// The time zones of the settings, in terms of the UTC offset. The list is
/// hard-coded, because ICU enumerates more than 400 zones.
pub const KNOWN_TIMEZONE_IDS: &[&str] = &[
    "Pacific/Midway",
    "Pacific/Honolulu",
    "America/Anchorage",
    "America/Los_Angeles",
    "America/Tijuana",
    "America/Phoenix",
    "America/Chihuahua",
    "America/Denver",
    "America/Vancouver",
    "America/Mazatlan",
    "America/Regina",
    "America/Edmonton",
    "America/Costa_Rica",
    "America/Chicago",
    "America/Mexico_City",
    "America/Tegucigalpa",
    "Pacific/Easter",
    "America/Bogota",
    "America/Lima",
    "America/New_York",
    "America/Toronto",
    "America/Winnipeg",
    "America/Caracas",
    "America/Barbados",
    "America/Halifax",
    "America/Manaus",
    "America/Santiago",
    "America/St_Johns",
    "America/Araguaina",
    "America/Argentina/Buenos_Aires",
    "America/Argentina/San_Luis",
    "America/Montevideo",
    "America/Santiago",
    "America/Sao_Paulo",
    "America/Godthab",
    "Atlantic/South_Georgia",
    "Atlantic/Cape_Verde",
    UTC_TIMEZONE_NAME,
    "Atlantic/Azores",
    "Atlantic/Reykjavik",
    "Atlantic/St_Helena",
    "Africa/Casablanca",
    "Atlantic/Faroe",
    "Europe/Dublin",
    "Europe/Lisbon",
    "Europe/London",
    "Europe/Amsterdam",
    "Europe/Belgrade",
    "Europe/Berlin",
    "Europe/Bratislava",
    "Europe/Brussels",
    "Europe/Budapest",
    "Europe/Copenhagen",
    "Europe/Ljubljana",
    "Europe/Madrid",
    "Europe/Malta",
    "Europe/Oslo",
    "Europe/Paris",
    "Europe/Prague",
    "Europe/Rome",
    "Europe/Stockholm",
    "Europe/Sarajevo",
    "Europe/Tirane",
    "Europe/Vaduz",
    "Europe/Vienna",
    "Europe/Warsaw",
    "Europe/Zagreb",
    "Europe/Zurich",
    "Africa/Windhoek",
    "Africa/Lagos",
    "Africa/Brazzaville",
    "Africa/Cairo",
    "Africa/Harare",
    "Africa/Maputo",
    "Africa/Johannesburg",
    "Europe/Kaliningrad",
    "Europe/Athens",
    "Europe/Bucharest",
    "Europe/Chisinau",
    "Europe/Helsinki",
    "Europe/Istanbul",
    "Europe/Kiev",
    "Europe/Riga",
    "Europe/Sofia",
    "Europe/Tallinn",
    "Europe/Vilnius",
    "Asia/Amman",
    "Asia/Beirut",
    "Asia/Jerusalem",
    "Africa/Nairobi",
    "Asia/Baghdad",
    "Asia/Riyadh",
    "Asia/Kuwait",
    "Europe/Minsk",
    "Europe/Moscow",
    "Asia/Tehran",
    "Europe/Samara",
    "Asia/Dubai",
    "Asia/Tbilisi",
    "Indian/Mauritius",
    "Asia/Baku",
    "Asia/Yerevan",
    "Asia/Kabul",
    "Asia/Karachi",
    "Asia/Aqtobe",
    "Asia/Ashgabat",
    "Asia/Oral",
    "Asia/Yekaterinburg",
    "Asia/Calcutta",
    "Asia/Colombo",
    "Asia/Katmandu",
    "Asia/Omsk",
    "Asia/Almaty",
    "Asia/Dhaka",
    "Asia/Novosibirsk",
    "Asia/Rangoon",
    "Asia/Bangkok",
    "Asia/Jakarta",
    "Asia/Krasnoyarsk",
    "Asia/Novokuznetsk",
    "Asia/Ho_Chi_Minh",
    "Asia/Phnom_Penh",
    "Asia/Vientiane",
    "Asia/Shanghai",
    "Asia/Hong_Kong",
    "Asia/Kuala_Lumpur",
    "Asia/Singapore",
    "Asia/Manila",
    "Asia/Taipei",
    "Asia/Ulaanbaatar",
    "Asia/Makassar",
    "Asia/Irkutsk",
    "Asia/Yakutsk",
    "Australia/Perth",
    "Australia/Eucla",
    "Asia/Seoul",
    "Asia/Tokyo",
    "Asia/Jayapura",
    "Asia/Sakhalin",
    "Asia/Vladivostok",
    "Asia/Magadan",
    "Australia/Darwin",
    "Australia/Adelaide",
    "Pacific/Guam",
    "Australia/Brisbane",
    "Australia/Hobart",
    "Australia/Sydney",
    "Asia/Anadyr",
    "Pacific/Port_Moresby",
    "Asia/Kamchatka",
    "Pacific/Fiji",
    "Pacific/Majuro",
    "Pacific/Auckland",
    "Pacific/Tongatapu",
    "Pacific/Apia",
    "Pacific/Kiritimati",
];

/// The calls of `icu::TimeZone` that are not in [`IcuTimeZone`]: creating,
/// copying and setting the process default time zone.
pub trait TimeZoneFactory {
    /// `icu::TimeZone::createTimeZone(id)`. An unknown ID gives the zone that
    /// ICU makes for it.
    fn create_time_zone(&self, id: &str) -> Box<dyn IcuTimeZone>;
    /// `icu::TimeZone::createDefault()`.
    fn create_default(&self) -> Box<dyn IcuTimeZone>;
    /// `clone()`.
    fn clone_time_zone(&self, zone: &dyn IcuTimeZone) -> Box<dyn IcuTimeZone>;
    /// `icu::TimeZone::setDefault(zone)`: sets the default of the process.
    fn set_default(&self, zone: &dyn IcuTimeZone);
}

/// The file system calls of the settings. They work on the paths of the
/// constants above.
pub trait TimezoneFileSystem {
    /// `readlink(path)`: the target of the link, or `None` when it cannot be read.
    fn read_link(&self, path: &str) -> Option<Vec<u8>>;
    /// `base::PathExists`.
    fn path_exists(&self, path: &str) -> bool;
    /// `base::DeleteFile`: returns whether the file was removed.
    fn delete_file(&self, path: &str) -> bool;
    /// `symlink(target, link)`: returns whether the link was made.
    fn create_symlink(&self, target: &str, link: &str) -> bool;
    /// `base::ReplaceFile(from, to, NULL)`: returns whether it succeeded.
    fn replace_file(&self, from: &str, to: &str) -> bool;
}

/// `ash::system::TimezoneSettings::Observer`.
pub trait TimezoneObserver {
    /// Called when the time zone has changed.
    fn timezone_changed(&self, timezone: &dyn IcuTimeZone);
}

/// `ash::system::TimezoneSettings`: access to the time zone of the system.
pub trait TimezoneSettings {
    /// Returns the current time zone.
    fn get_timezone(&self) -> &dyn IcuTimeZone;

    /// Returns the ID of the current time zone, which is also the value of the
    /// timezone pref.
    fn get_current_timezone_id(&self) -> Vec<u16> {
        get_timezone_id(self.get_timezone())
    }

    /// Sets the current time zone and notifies all observers.
    fn set_timezone(&mut self, timezone: &dyn IcuTimeZone);

    /// Sets the time zone with the ID `timezone_id` (UTF-16 units).
    fn set_timezone_from_id(&mut self, timezone_id: &[u16]);

    /// Adds an observer. Observers are held weakly, as in C++ they are not owned.
    fn add_observer(&self, observer: &Rc<dyn TimezoneObserver>);
    /// Removes an observer. Removing one that was not added does nothing.
    fn remove_observer(&self, observer: &Rc<dyn TimezoneObserver>);

    /// Returns the known time zones.
    fn get_timezone_list(&self) -> &[Box<dyn IcuTimeZone>];
}

/// `TimezoneSettings::GetTimezoneID`: the ID of `timezone`, in UTF-16 units.
pub fn get_timezone_id(timezone: &dyn IcuTimeZone) -> Vec<u16> {
    timezone.get_id().encode_utf16().collect()
}

/// `GetTimezoneIDAsString`: the time zone that the system link points to, as
/// the part of its target after `/usr/share/zoneinfo/`. Returns an empty value
/// when the link cannot be read or does not point into that directory.
pub fn get_timezone_id_as_bytes(fs: &dyn TimezoneFileSystem) -> Vec<u8> {
    let Some(mut target) = fs.read_link(TIMEZONE_SYMLINK) else {
        return Vec::new();
    };
    // `readlink` writes at most the size of the buffer minus one byte.
    target.truncate(READLINK_BUFFER_SIZE - 1);
    match target.strip_prefix(TIMEZONE_FILES_DIR.as_bytes()) {
        Some(remainder) => remainder.to_vec(),
        None => Vec::new(),
    }
}

/// `SetTimezoneIDFromString`: points the system link at the file of the time
/// zone `id`. The new link is first made at `TIMEZONE_SYMLINK2` and then moved
/// over `TIMEZONE_SYMLINK`, so that the change is atomic. Does nothing when
/// the time zone file does not exist.
pub fn set_timezone_id_from_string(fs: &dyn TimezoneFileSystem, id: &str) {
    let timezone_file = format!("{TIMEZONE_FILES_DIR}{id}");
    if !fs.path_exists(&timezone_file) {
        return;
    }
    // Delete the old second link if it exists.
    fs.delete_file(TIMEZONE_SYMLINK2);
    if !fs.create_symlink(&timezone_file, TIMEZONE_SYMLINK2) {
        return;
    }
    fs.replace_file(TIMEZONE_SYMLINK2, TIMEZONE_SYMLINK);
}

/// Makes the list of `KNOWN_TIMEZONE_IDS` with `factory`.
fn build_timezone_list(factory: &dyn TimeZoneFactory) -> Vec<Box<dyn IcuTimeZone>> {
    KNOWN_TIMEZONE_IDS
        .iter()
        .map(|id| factory.create_time_zone(id))
        .collect()
}

/// `GetKnownTimezoneOrNull`, with the list of the settings. Returns `timezone`
/// when no known time zone matches it.
fn known_or<'a>(
    timezones: &'a [Box<dyn IcuTimeZone>],
    timezone: &'a dyn IcuTimeZone,
) -> &'a dyn IcuTimeZone {
    get_known_timezone_or_null(timezone, timezones).unwrap_or(timezone)
}

/// The state and logic that the C++ `TimezoneSettingsBaseImpl` has in common.
struct TimezoneSettingsBaseImpl {
    observers: ObserverList<dyn TimezoneObserver>,
    timezones: Vec<Box<dyn IcuTimeZone>>,
    timezone: Box<dyn IcuTimeZone>,
    factory: Box<dyn TimeZoneFactory>,
}

impl TimezoneSettingsBaseImpl {
    /// `TimezoneSettingsBaseImpl::TimezoneSettingsBaseImpl` takes the list of
    /// the known time zones. The time zone is then set by the caller.
    fn new(
        factory: Box<dyn TimeZoneFactory>,
        timezone_for: impl FnOnce(&dyn TimeZoneFactory, &[Box<dyn IcuTimeZone>]) -> Box<dyn IcuTimeZone>,
    ) -> Self {
        let timezones = build_timezone_list(factory.as_ref());
        let timezone = timezone_for(factory.as_ref(), &timezones);
        Self {
            observers: ObserverList::default(),
            timezones,
            timezone,
            factory,
        }
    }

    /// `SetTimezoneFromID` builds the zone of the ID, then calls `SetTimezone`.
    fn zone_from_id(&self, timezone_id: &[u16]) -> Box<dyn IcuTimeZone> {
        self.factory
            .create_time_zone(&String::from_utf16_lossy(timezone_id))
    }

    /// The common part of `SetTimezone`. The known time zone is the one of the
    /// list with the same rules, or `timezone` itself. The current time zone
    /// becomes a clone of it; `before_default` runs with its ID; then it becomes
    /// the process default and the observers are notified with it.
    fn set_timezone(
        &mut self,
        timezone: &dyn IcuTimeZone,
        before_default: &dyn Fn(&dyn IcuTimeZone),
    ) {
        let known = known_or(&self.timezones, timezone);
        self.timezone = self.factory.clone_time_zone(known);
        before_default(known);
        self.factory.set_default(known);
        self.observers
            .notify(|observer| observer.timezone_changed(known));
    }
}

/// The C++ `TimezoneSettingsImpl`: the time zone of the system. Changing it
/// also changes the link of the system through a background task.
pub struct TimezoneSettingsImpl {
    base: TimezoneSettingsBaseImpl,
    post_set_timezone_id: Box<dyn Fn(String)>,
}

impl TimezoneSettingsImpl {
    /// `TimezoneSettingsImpl::TimezoneSettingsImpl`. Reads the time zone of the
    /// system link through `fs`, and uses the fallback time zone when that fails.
    /// `post_set_timezone_id` receives the ID of each new time zone; in C++ it
    /// posts `SetTimezoneIDFromString` to a best-effort background thread.
    pub fn new(
        factory: Box<dyn TimeZoneFactory>,
        fs: &dyn TimezoneFileSystem,
        post_set_timezone_id: Box<dyn Fn(String)>,
    ) -> Self {
        let base = TimezoneSettingsBaseImpl::new(factory, |factory, timezones| {
            let mut id = get_timezone_id_as_bytes(fs);
            if id.is_empty() {
                id = FALLBACK_TIME_ZONE_ID.as_bytes().to_vec();
            }
            let mut timezone = factory.create_time_zone(&String::from_utf8_lossy(&id));
            // Store a known time zone equivalent to id in `timezone`. It is not
            // needed to update the file system: the rules are the same.
            if let Some(known) = get_known_timezone_or_null(timezone.as_ref(), timezones) {
                if !known.equals(timezone.as_ref()) {
                    timezone = factory.clone_time_zone(known);
                }
            }
            factory.set_default(timezone.as_ref());
            timezone
        });
        Self {
            base,
            post_set_timezone_id,
        }
    }
}

impl TimezoneSettings for TimezoneSettingsImpl {
    fn get_timezone(&self) -> &dyn IcuTimeZone {
        self.base.timezone.as_ref()
    }

    fn set_timezone(&mut self, timezone: &dyn IcuTimeZone) {
        let post = &self.post_set_timezone_id;
        self.base
            .set_timezone(timezone, &|known| post(known.get_id()));
    }

    fn set_timezone_from_id(&mut self, timezone_id: &[u16]) {
        let zone = self.base.zone_from_id(timezone_id);
        TimezoneSettings::set_timezone(self, zone.as_ref());
    }

    fn add_observer(&self, observer: &Rc<dyn TimezoneObserver>) {
        self.base.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn TimezoneObserver>) {
        self.base.observers.remove(observer);
    }

    fn get_timezone_list(&self) -> &[Box<dyn IcuTimeZone>] {
        &self.base.timezones
    }
}

/// The C++ `TimezoneSettingsStubImpl`: the time zone of the process, used on
/// Linux desktop. Changing it does not touch the system.
pub struct TimezoneSettingsStubImpl {
    base: TimezoneSettingsBaseImpl,
}

impl TimezoneSettingsStubImpl {
    /// `TimezoneSettingsStubImpl::TimezoneSettingsStubImpl`: starts with the
    /// default time zone of ICU, or the known time zone with the same rules.
    pub fn new(factory: Box<dyn TimeZoneFactory>) -> Self {
        let base = TimezoneSettingsBaseImpl::new(factory, |factory, timezones| {
            let timezone = factory.create_default();
            match get_known_timezone_or_null(timezone.as_ref(), timezones) {
                Some(known) if !known.equals(timezone.as_ref()) => factory.clone_time_zone(known),
                _ => timezone,
            }
        });
        Self { base }
    }
}

impl TimezoneSettings for TimezoneSettingsStubImpl {
    fn get_timezone(&self) -> &dyn IcuTimeZone {
        self.base.timezone.as_ref()
    }

    fn set_timezone(&mut self, timezone: &dyn IcuTimeZone) {
        self.base.set_timezone(timezone, &|_| {});
    }

    fn set_timezone_from_id(&mut self, timezone_id: &[u16]) {
        let zone = self.base.zone_from_id(timezone_id);
        TimezoneSettings::set_timezone(self, zone.as_ref());
    }

    fn add_observer(&self, observer: &Rc<dyn TimezoneObserver>) {
        self.base.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn TimezoneObserver>) {
        self.base.observers.remove(observer);
    }

    fn get_timezone_list(&self) -> &[Box<dyn IcuTimeZone>] {
        &self.base.timezones
    }
}

/// `TimezoneSettings::GetInstance`: the settings of the system when
/// `running_on_chromeos` is true, else the stub. The C++ returns a singleton;
/// here the caller keeps the object that is made.
pub fn get_instance(
    running_on_chromeos: bool,
    factory: Box<dyn TimeZoneFactory>,
    fs: &dyn TimezoneFileSystem,
    post_set_timezone_id: Box<dyn Fn(String)>,
) -> Box<dyn TimezoneSettings> {
    if running_on_chromeos {
        Box::new(TimezoneSettingsImpl::new(factory, fs, post_set_timezone_id))
    } else {
        Box::new(TimezoneSettingsStubImpl::new(factory))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};

    /// A time zone with an ID and its canonical ID. Two zones have the same
    /// rules when their canonical IDs are equal, as ICU has for an alias and its
    /// target.
    #[derive(Clone, Debug)]
    struct FakeZone {
        id: String,
        canonical: String,
    }

    impl IcuTimeZone for FakeZone {
        fn get_id(&self) -> String {
            self.id.clone()
        }

        fn get_canonical_id(&self, id: &str) -> Result<String, i32> {
            if id == self.id {
                Ok(self.canonical.clone())
            } else {
                Err(1)
            }
        }

        fn equals(&self, other: &dyn IcuTimeZone) -> bool {
            other.get_id() == self.id
        }

        fn has_same_rules(&self, other: &dyn IcuTimeZone) -> bool {
            canonical_of(&other.get_id()) == canonical_of(&self.id)
        }
    }

    /// The canonical names that the tests need. Each alias maps to its target,
    /// as in ICU; every other ID is canonical itself.
    fn canonical_of(id: &str) -> String {
        let alias = match id {
            "US/Pacific" => "America/Los_Angeles",
            "Canada/Pacific" => "America/Vancouver",
            "US/Central" => "America/Chicago",
            "Mexico/General" => "America/Mexico_City",
            "Asia/Ulan_Bator" => "Asia/Ulaanbaatar",
            "Asia/Saigon" => "Asia/Ho_Chi_Minh",
            _ => id,
        };
        alias.to_owned()
    }

    struct FakeFactory {
        default_id: String,
        defaults: RefCell<Vec<String>>,
    }

    impl FakeFactory {
        fn new(default_id: &str) -> Self {
            Self {
                default_id: default_id.to_owned(),
                defaults: RefCell::new(Vec::new()),
            }
        }
    }

    impl TimeZoneFactory for FakeFactory {
        fn create_time_zone(&self, id: &str) -> Box<dyn IcuTimeZone> {
            Box::new(FakeZone {
                id: id.to_owned(),
                canonical: canonical_of(id),
            })
        }

        fn create_default(&self) -> Box<dyn IcuTimeZone> {
            self.create_time_zone(&self.default_id)
        }

        fn clone_time_zone(&self, zone: &dyn IcuTimeZone) -> Box<dyn IcuTimeZone> {
            self.create_time_zone(&zone.get_id())
        }

        fn set_default(&self, zone: &dyn IcuTimeZone) {
            self.defaults.borrow_mut().push(zone.get_id());
        }
    }

    /// A file system with the links and files that a test sets up. It records
    /// the calls that change the files.
    #[derive(Default)]
    struct FakeFs {
        links: HashMap<String, Vec<u8>>,
        files: HashSet<String>,
        calls: RefCell<Vec<String>>,
    }

    impl TimezoneFileSystem for FakeFs {
        fn read_link(&self, path: &str) -> Option<Vec<u8>> {
            self.links.get(path).cloned()
        }

        fn path_exists(&self, path: &str) -> bool {
            self.files.contains(path)
        }

        fn delete_file(&self, path: &str) -> bool {
            self.calls.borrow_mut().push(format!("delete {path}"));
            true
        }

        fn create_symlink(&self, target: &str, link: &str) -> bool {
            self.calls
                .borrow_mut()
                .push(format!("symlink {target} {link}"));
            true
        }

        fn replace_file(&self, from: &str, to: &str) -> bool {
            self.calls.borrow_mut().push(format!("replace {from} {to}"));
            true
        }
    }

    struct Recorder {
        changed: RefCell<Vec<String>>,
    }

    impl TimezoneObserver for Recorder {
        fn timezone_changed(&self, timezone: &dyn IcuTimeZone) {
            self.changed.borrow_mut().push(timezone.get_id());
        }
    }

    fn link_to(fs: &mut FakeFs, id: &str) {
        let target = format!("{TIMEZONE_FILES_DIR}{id}");
        fs.links
            .insert(TIMEZONE_SYMLINK.to_owned(), target.into_bytes());
    }

    #[test]
    fn utc_name_is_etc_gmt() {
        assert_eq!(UTC_TIMEZONE_NAME, "Etc/GMT");
        assert!(KNOWN_TIMEZONE_IDS.contains(&UTC_TIMEZONE_NAME));
    }

    #[test]
    fn timezone_id_is_read_from_link_target() {
        let mut fs = FakeFs::default();
        link_to(&mut fs, "Asia/Tokyo");
        assert_eq!(get_timezone_id_as_bytes(&fs), b"Asia/Tokyo".to_vec());
    }

    #[test]
    fn timezone_id_is_empty_without_link_or_outside_directory() {
        let mut fs = FakeFs::default();
        assert!(get_timezone_id_as_bytes(&fs).is_empty());
        fs.links
            .insert(TIMEZONE_SYMLINK.to_owned(), b"/etc/localtime".to_vec());
        assert!(get_timezone_id_as_bytes(&fs).is_empty());
    }

    #[test]
    fn long_link_target_is_cut_to_the_buffer() {
        let mut fs = FakeFs::default();
        let mut target = TIMEZONE_FILES_DIR.as_bytes().to_vec();
        target.extend(std::iter::repeat_n(b'a', 400));
        fs.links.insert(TIMEZONE_SYMLINK.to_owned(), target);
        // readlink writes 255 bytes at most, and the directory takes 20 of them.
        let id = get_timezone_id_as_bytes(&fs);
        assert_eq!(id.len(), 255 - TIMEZONE_FILES_DIR.len());
    }

    #[test]
    fn set_timezone_id_from_string_needs_the_file() {
        let fs = FakeFs::default();
        set_timezone_id_from_string(&fs, "Asia/Tokyo");
        assert!(fs.calls.borrow().is_empty());
    }

    #[test]
    fn set_timezone_id_from_string_moves_the_new_link() {
        let mut fs = FakeFs::default();
        fs.files.insert("/usr/share/zoneinfo/Asia/Tokyo".to_owned());
        set_timezone_id_from_string(&fs, "Asia/Tokyo");
        assert_eq!(
            *fs.calls.borrow(),
            vec![
                "delete /var/lib/timezone/localtime2".to_owned(),
                "symlink /usr/share/zoneinfo/Asia/Tokyo /var/lib/timezone/localtime2".to_owned(),
                "replace /var/lib/timezone/localtime2 /var/lib/timezone/localtime".to_owned(),
            ]
        );
    }

    #[test]
    fn system_settings_start_with_the_link_zone() {
        let mut fs = FakeFs::default();
        link_to(&mut fs, "Asia/Tokyo");
        let factory = Box::new(FakeFactory::new("America/New_York"));
        let settings = TimezoneSettingsImpl::new(factory, &fs, Box::new(|_| {}));
        assert_eq!(settings.get_timezone().get_id(), "Asia/Tokyo");
        assert_eq!(
            settings.get_current_timezone_id(),
            "Asia/Tokyo".encode_utf16().collect::<Vec<u16>>()
        );
    }

    #[test]
    fn system_settings_fall_back_without_link() {
        let fs = FakeFs::default();
        let settings = TimezoneSettingsImpl::new(
            Box::new(FakeFactory::new("America/New_York")),
            &fs,
            Box::new(|_| {}),
        );
        assert_eq!(settings.get_timezone().get_id(), FALLBACK_TIME_ZONE_ID);
    }

    #[test]
    fn set_timezone_uses_known_zone_and_posts_its_id() {
        let fs = FakeFs::default();
        let posted = Rc::new(RefCell::new(Vec::<String>::new()));
        let posted_in = posted.clone();
        let mut settings = TimezoneSettingsImpl::new(
            Box::new(FakeFactory::new("America/New_York")),
            &fs,
            Box::new(move |id| posted_in.borrow_mut().push(id)),
        );
        let recorder: Rc<dyn TimezoneObserver> = Rc::new(Recorder {
            changed: RefCell::new(Vec::new()),
        });
        settings.add_observer(&recorder);
        let input = FakeZone {
            id: "US/Pacific".to_owned(),
            canonical: "America/Los_Angeles".to_owned(),
        };
        settings.set_timezone(&input);
        assert_eq!(settings.get_timezone().get_id(), "America/Los_Angeles");
        assert_eq!(*posted.borrow(), vec!["America/Los_Angeles".to_owned()]);
    }

    #[test]
    fn set_timezone_from_id_notifies_observers_once_each() {
        let recorder = Rc::new(Recorder {
            changed: RefCell::new(Vec::new()),
        });
        let mut settings =
            TimezoneSettingsStubImpl::new(Box::new(FakeFactory::new("America/New_York")));
        let observer: Rc<dyn TimezoneObserver> = recorder.clone();
        settings.add_observer(&observer);
        settings.add_observer(&observer);
        let id: Vec<u16> = "Europe/Paris".encode_utf16().collect();
        settings.set_timezone_from_id(&id);
        assert_eq!(*recorder.changed.borrow(), vec!["Europe/Paris".to_owned()]);
        settings.remove_observer(&observer);
        settings.set_timezone_from_id(&id);
        assert_eq!(recorder.changed.borrow().len(), 1);
    }

    /// `KnownTimeZoneTest.IdMatch` of timezone_settings_unittest.cc. The ICU
    /// canonical IDs of the aliases come from `canonical_of`.
    #[test]
    fn known_time_zone_id_match() {
        let test_list = [
            "America/Los_Angeles",
            "America/Vancouver",
            "America/Chicago",
            "America/Winnipeg",
            "America/Mexico_City",
            "America/Buenos_Aires",
            "Asia/Ho_Chi_Minh",
            "Asia/Seoul",
            "Europe/Athens",
            "Asia/Ulaanbaatar",
        ];
        let timezones: Vec<Box<dyn IcuTimeZone>> = test_list
            .iter()
            .map(|id| {
                Box::new(FakeZone {
                    id: (*id).to_owned(),
                    canonical: canonical_of(id),
                }) as Box<dyn IcuTimeZone>
            })
            .collect();
        let factory = FakeFactory::new("America/New_York");
        let cases = [
            ("America/Los_Angeles", "America/Los_Angeles"),
            ("America/Vancouver", "America/Vancouver"),
            ("America/Winnipeg", "America/Winnipeg"),
            ("Asia/Seoul", "Asia/Seoul"),
            ("Canada/Pacific", "America/Vancouver"),
            ("US/Pacific", "America/Los_Angeles"),
            ("US/Central", "America/Chicago"),
            ("Mexico/General", "America/Mexico_City"),
            ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
            ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
        ];
        for (input_id, expected_id) in cases {
            let input = factory.create_time_zone(input_id);
            let actual = get_known_timezone_or_null(input.as_ref(), &timezones);
            let actual = actual.map(|zone| zone.get_id());
            assert_eq!(actual.as_deref(), Some(expected_id), "input={input_id}");
        }
    }

    /// `KnownTimeZoneTest.NoMatch` of timezone_settings_unittest.cc. None of the
    /// six IDs is an alias of a listed zone, so none has the same rules as one.
    #[test]
    fn known_time_zone_no_match() {
        let test_list = [
            "America/Los_Angeles",
            "America/Vancouver",
            "America/Chicago",
            "America/Winnipeg",
            "America/Mexico_City",
            "America/Buenos_Aires",
            "Asia/Ho_Chi_Minh",
            "Asia/Seoul",
            "Europe/Athens",
            "Asia/Ulaanbaatar",
        ];
        let timezones: Vec<Box<dyn IcuTimeZone>> = test_list
            .iter()
            .map(|id| {
                Box::new(FakeZone {
                    id: (*id).to_owned(),
                    canonical: canonical_of(id),
                }) as Box<dyn IcuTimeZone>
            })
            .collect();
        let factory = FakeFactory::new("America/New_York");
        let no_match_list = [
            "Africa/Juba",
            "Africa/Tripoli",
            "America/Tijuana",
            "Europe/Sofia",
            "America/Argentina/Cordoba",
            "Asia/Tokyo",
        ];
        for input_id in no_match_list {
            let input = factory.create_time_zone(input_id);
            let actual = get_known_timezone_or_null(input.as_ref(), &timezones);
            assert!(actual.is_none(), "input={input_id}");
        }
    }

    #[test]
    fn stub_never_touches_the_system() {
        let factory = Box::new(FakeFactory::new("America/New_York"));
        let mut settings = TimezoneSettingsStubImpl::new(factory);
        let input = FakeZone {
            id: "Asia/Saigon".to_owned(),
            canonical: "Asia/Ho_Chi_Minh".to_owned(),
        };
        settings.set_timezone(&input);
        assert_eq!(settings.get_timezone().get_id(), "Asia/Ho_Chi_Minh");
    }

    #[test]
    fn stub_default_is_replaced_by_known_zone_with_same_rules() {
        // The default is an alias, so the known zone with the same canonical ID wins.
        let settings = TimezoneSettingsStubImpl::new(Box::new(FakeFactory::new("Asia/Saigon")));
        assert_eq!(settings.get_timezone().get_id(), "Asia/Ho_Chi_Minh");
        assert_eq!(settings.get_timezone_list().len(), KNOWN_TIMEZONE_IDS.len());
    }

    #[test]
    fn get_instance_picks_the_implementation() {
        let fs = FakeFs::default();
        let on_chromeos = get_instance(
            true,
            Box::new(FakeFactory::new("America/New_York")),
            &fs,
            Box::new(|_| {}),
        );
        assert_eq!(on_chromeos.get_timezone().get_id(), FALLBACK_TIME_ZONE_ID);
        let stub = get_instance(
            false,
            Box::new(FakeFactory::new("America/New_York")),
            &fs,
            Box::new(|_| {}),
        );
        assert_eq!(stub.get_timezone().get_id(), "America/New_York");
    }
}
