// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/crash/core/common/crash_keys.{h,cc}`: the crash keys for
//! the command line, the feature flags, the metrics client ID and the printers.
//!
//! The C++ statics are statics here, and the `NoDestructor` deques are
//! `Mutex<Vec<..>>`s. The names of the dynamic keys are leaked to get the
//! `'static` names that [`CrashKeyString`] needs. The C++ keeps them for the
//! whole process too.
//!
//! The Crashpad annotations are used, as on Linux. The `Tag::kArray` of the
//! printer keys has no counterpart in [`CrashKeyString`], so they are plain keys.

use std::sync::Mutex;

use chromium_base::command_line::CommandLine;
use components_crash_s1::crash_key::CrashKeyString;

/// `base::kWhitespaceASCII`: the characters that `TRIM_WHITESPACE` removes.
const ASCII_WHITESPACE: [char; 6] = ['\t', '\u{0B}', '\u{0C}', ' ', '\n', '\r'];

/// `base::switches::kEnableFeatures`.
const ENABLE_FEATURES: &str = "enable-features";
/// `base::switches::kDisableFeatures`.
const DISABLE_FEATURES: &str = "disable-features";

/// A function that returns true if `flag` is a switch to leave out of crash keys.
pub type SwitchFilterFunction = fn(&str) -> bool;

/// A crash key with a name that is known at run time.
pub struct CrashKeyWithName {
    name: &'static str,
    crash_key: CrashKeyString<64>,
}

impl CrashKeyWithName {
    /// Creates the key. The name is kept for the life of the process.
    pub fn new(name: String) -> Self {
        let name: &'static str = Box::leak(name.into_boxed_str());
        CrashKeyWithName {
            name,
            crash_key: CrashKeyString::new(name),
        }
    }

    /// The name of the key.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The value of the key, empty when it is not set.
    pub fn value(&self) -> Vec<u8> {
        components_crash_s1::crash_key::Annotation::value(&self.crash_key)
    }

    pub fn clear(&self) {
        self.crash_key.clear();
    }

    pub fn set(&self, value: &[u8]) {
        self.crash_key.set(value);
    }
}

// Clears the `metrics_client_id` in C++. On Linux the client ID belongs to
// Crashpad, so the C++ sets nothing, and that is ported here as nothing.

/// Sets the metrics client ID from a GUID. Does nothing on Linux, where Crashpad
/// keeps the client ID. The C++ code for other builds is not ported.
pub fn set_metrics_client_id_from_guid(_metrics_client_guid: &str) {}

/// Clears the metrics client ID. Does nothing, as in C++.
pub fn clear_metrics_client_id() {}

static NUM_SWITCHES_KEY: CrashKeyString<4> = CrashKeyString::new("num-switches");

static SWITCHES_CRASH_KEYS: Mutex<Vec<&'static CrashKeyString<64>>> = Mutex::new(Vec::new());

static ENABLED_FEATURES_CRASH_KEYS: Mutex<Vec<CrashKeyWithName>> = Mutex::new(Vec::new());

static DISABLED_FEATURES_CRASH_KEYS: Mutex<Vec<CrashKeyWithName>> = Mutex::new(Vec::new());

static PRINTER_INFO_KEYS: [CrashKeyString<64>; 4] = [
    CrashKeyString::new("prn-info-1"),
    CrashKeyString::new("prn-info-2"),
    CrashKeyString::new("prn-info-3"),
    CrashKeyString::new("prn-info-4"),
];

/// Locks a global list of keys. A poisoned lock is still used, since a key list
/// has no invariant that a panic can break.
fn lock<T>(list: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    list.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Returns the crash keys for the switches, in order. The list is not shrunk.
pub fn switches_crash_keys() -> Vec<&'static CrashKeyString<64>> {
    lock(&SWITCHES_CRASH_KEYS).clone()
}

/// Sets the "num-switches" key, and a key per switch named "switch-N", from
/// `command_line`. A switch for which `skip_filter` returns true is left out.
///
/// The C++ walks `argv`. `CommandLine` keeps its switches in name order, so the
/// switches come first in name order, followed by the arguments, each as
/// `--name=value` or `--name`. Use [`set_switches_from_argv`] to keep the order
/// of a command line.
pub fn set_switches_from_command_line(
    command_line: &CommandLine,
    skip_filter: Option<SwitchFilterFunction>,
) {
    let argv: Vec<String> = command_line
        .switches()
        .iter()
        .map(|(name, value)| {
            if value.is_empty() {
                format!("--{name}")
            } else {
                format!("--{name}={value}")
            }
        })
        .chain(command_line.args().iter().cloned())
        .collect();
    set_switches_from_argv(&argv, skip_filter);
}

/// Sets the "num-switches" key, and a key per switch named "switch-N", from
/// `argv`: the switches and the arguments, in order, without the program. This
/// is the C++ `SetSwitchesFromCommandLine` loop. A switch for which
/// `skip_filter` returns true is left out.
pub fn set_switches_from_argv(argv: &[String], skip_filter: Option<SwitchFilterFunction>) {
    // Set the number of switches in case some switches are left out.
    NUM_SWITCHES_KEY.set(argv.len().to_string().as_bytes());

    let mut keys = lock(&SWITCHES_CRASH_KEYS);
    let mut key_i = 0usize;
    // Stop if there are too many switches to hold in crash keys, but still keep
    // going over the list, as the C++ does.
    for switch_str in argv {
        // Skip uninteresting switches.
        if skip_filter.is_some_and(|filter| filter(switch_str)) {
            continue;
        }
        if key_i >= keys.len() {
            let name = format!("switch-{}", key_i + 1);
            let leaked: &'static str = Box::leak(name.into_boxed_str());
            keys.push(Box::leak(Box::new(CrashKeyString::new(leaked))));
        }
        if let Some(key) = keys.get(key_i) {
            key.set(switch_str.as_bytes());
        }
        key_i += 1;
    }
    // Clear any remaining switches.
    for key in keys.iter().skip(key_i) {
        key.clear();
    }
}

/// The keys of the enabled features, as `GetEnabledFeaturesCrashKeys`.
pub fn get_enabled_features_crash_keys() -> &'static Mutex<Vec<CrashKeyWithName>> {
    &ENABLED_FEATURES_CRASH_KEYS
}

/// The keys of the disabled features, as `GetDisabledFeaturesCrashKeys`.
pub fn get_disabled_features_crash_keys() -> &'static Mutex<Vec<CrashKeyWithName>> {
    &DISABLED_FEATURES_CRASH_KEYS
}

/// Splits the comma separated feature list, and sets one key per feature. The
/// keys beyond the list are cleared.
fn split_and_populate_feature_crash_keys(
    crash_keys: &Mutex<Vec<CrashKeyWithName>>,
    comma_separated_feature_list: &str,
    crash_key_name_prefix: &str,
) {
    let mut keys = lock(crash_keys);
    // The keys are never destroyed, so the old ones are cleared first.
    for crash_key in keys.iter() {
        crash_key.clear();
    }
    let features = comma_separated_feature_list
        .split(',')
        .map(|feature| feature.trim_matches(ASCII_WHITESPACE))
        .filter(|feature| !feature.is_empty());
    for (i, feature) in features.enumerate() {
        if keys.len() <= i {
            keys.push(CrashKeyWithName::new(format!(
                "{crash_key_name_prefix}-{}",
                i + 1
            )));
        }
        if let Some(key) = keys.get(i) {
            key.set(feature.as_bytes());
        }
    }
}

/// Sets "commandline-enabled-feature-1", ... and "commandline-disabled-feature-1",
/// ... from `--enable-features` and `--disable-features`.
pub fn set_features_from_command_line(command_line: &CommandLine) {
    split_and_populate_feature_crash_keys(
        get_enabled_features_crash_keys(),
        command_line.switch_value(ENABLE_FEATURES),
        "commandline-enabled-feature",
    );
    split_and_populate_feature_crash_keys(
        get_disabled_features_crash_keys(),
        command_line.switch_value(DISABLE_FEATURES),
        "commandline-disabled-feature",
    );
}

/// The default filter of [`set_switches_from_command_line`]: it leaves out the
/// feature switches and the flag sentinels.
pub fn is_default_boring_switch(flag: &str) -> bool {
    // Flag sentinels are given as raw strings, to avoid a dependency on the
    // webui flags.
    const IGNORE_SWITCHES: [&str; 4] = [
        ENABLE_FEATURES,
        DISABLE_FEATURES,
        "flag-switches-begin",
        "flag-switches-end",
    ];
    let Some(without_dashes) = flag.strip_prefix("--") else {
        return false;
    };
    let switch_name = match without_dashes.find('=') {
        Some(end) => without_dashes.get(..end).unwrap_or(without_dashes),
        None => without_dashes,
    };
    IGNORE_SWITCHES.contains(&switch_name)
}

/// Clears all the command line crash keys.
pub fn reset_command_line_for_testing() {
    NUM_SWITCHES_KEY.clear();
    for key in lock(&SWITCHES_CRASH_KEYS).iter() {
        key.clear();
    }
    for key in lock(get_enabled_features_crash_keys()).iter() {
        key.clear();
    }
    for key in lock(get_disabled_features_crash_keys()).iter() {
        key.clear();
    }
}

/// Sets the printer info, as a scope. `data` holds no more than 4 strings, and
/// each may be truncated. If `data` is empty, `printer_name` is used. The keys are
/// cleared when the value is dropped.
pub struct ScopedPrinterInfo;

impl ScopedPrinterInfo {
    /// # Panics
    ///
    /// Panics if `data` has more than 4 strings, as the C++ `CHECK_LE` does.
    pub fn new(printer_name: &str, data: Vec<String>) -> Self {
        assert!(
            data.len() <= PRINTER_INFO_KEYS.len(),
            "at most 4 printer info strings"
        );
        for (i, key) in PRINTER_INFO_KEYS.iter().enumerate() {
            match data.get(i) {
                Some(value) => key.set(value.as_bytes()),
                None => key.clear(),
            }
        }
        if data.is_empty() {
            // No strings were provided, so store the printer name.
            if let Some(key) = PRINTER_INFO_KEYS.first() {
                key.set(printer_name.as_bytes());
            }
        }
        ScopedPrinterInfo
    }
}

impl Drop for ScopedPrinterInfo {
    fn drop(&mut self) {
        for key in &PRINTER_INFO_KEYS {
            key.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use components_crash_s1::crash_key::Annotation;

    use super::*;

    /// The crash keys are global, so the tests take turns.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Runs `body` with the crash keys reset, and resets them again afterwards.
    fn with_crash_keys(body: impl FnOnce()) {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        reset_command_line_for_testing();
        body();
        reset_command_line_for_testing();
    }

    /// The value of the crash key named `name`, empty when it is not set or does
    /// not exist. The keys are read directly, since the crash report's annotation
    /// list is installed by the embedder, and it is not here.
    fn value(name: &str) -> String {
        let mut statics: Vec<&dyn Annotation> = vec![&NUM_SWITCHES_KEY];
        statics.extend(PRINTER_INFO_KEYS.iter().map(|key| key as &dyn Annotation));
        for key in switches_crash_keys() {
            statics.push(key);
        }
        if let Some(key) = statics.into_iter().find(|key| key.name() == name) {
            return String::from_utf8_lossy(&key.value()).into_owned();
        }
        for list in [
            get_enabled_features_crash_keys(),
            get_disabled_features_crash_keys(),
        ] {
            let keys = lock(list);
            if let Some(key) = keys.iter().find(|key| key.name() == name) {
                return String::from_utf8_lossy(&key.value()).into_owned();
            }
        }
        String::new()
    }

    #[test]
    fn features() {
        with_crash_keys(|| {
            // Command line features are split into individual crash keys.
            let command_line = CommandLine::from_argv([
                "chrome",
                "--enable-features=FeatureOne,FeatureTwo<Trial",
                "--disable-features=FeatureThree",
            ]);
            set_features_from_command_line(&command_line);
            assert_eq!("FeatureOne", value("commandline-enabled-feature-1"));
            assert_eq!("FeatureTwo<Trial", value("commandline-enabled-feature-2"));
            assert!(value("commandline-enabled-feature-3").is_empty());
            assert_eq!("FeatureThree", value("commandline-disabled-feature-1"));
            assert!(value("commandline-disabled-feature-2").is_empty());

            // Fewer features clear the old keys.
            let command_line = CommandLine::from_argv(["chrome", "--enable-features=OnlyOne"]);
            set_features_from_command_line(&command_line);
            assert_eq!("OnlyOne", value("commandline-enabled-feature-1"));
            assert!(value("commandline-enabled-feature-2").is_empty());
            assert!(value("commandline-disabled-feature-1").is_empty());

            // Reset clears the feature keys as well.
            let command_line = CommandLine::from_argv([
                "chrome",
                "--enable-features=OnlyOne",
                "--disable-features=DisabledOne",
            ]);
            set_features_from_command_line(&command_line);
            assert_eq!("OnlyOne", value("commandline-enabled-feature-1"));
            assert_eq!("DisabledOne", value("commandline-disabled-feature-1"));
            reset_command_line_for_testing();
            assert!(value("commandline-enabled-feature-1").is_empty());
            assert!(value("commandline-disabled-feature-1").is_empty());
        });
    }

    /// The switches of a command line, as `argv` strings, in order.
    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn is_boring_flag(flag: &str) -> bool {
        flag == "--boring"
    }

    #[test]
    fn switches() {
        with_crash_keys(|| {
            // Set three switches.
            set_switches_from_argv(&argv(&["--flag-1", "--flag-2", "--flag-3"]), None);
            assert_eq!("--flag-1", value("switch-1"));
            assert_eq!("--flag-2", value("switch-2"));
            assert_eq!("--flag-3", value("switch-3"));
            assert!(value("switch-4").is_empty());

            // Set more than 15 switches.
            let many: Vec<String> = (1..=17).map(|i| format!("--many-{i}")).collect();
            assert!(many.len() > 15);
            set_switches_from_argv(&many, None);
            assert_eq!("--many-1", value("switch-1"));
            assert_eq!("--many-9", value("switch-9"));
            assert_eq!("--many-15", value("switch-15"));
            assert!(!value("switch-16").is_empty());
            assert!(!value("switch-17").is_empty());

            // Set fewer to ensure that old ones are erased.
            let fewer: Vec<String> = (1..=5).map(|i| format!("--fewer-{i}")).collect();
            set_switches_from_argv(&fewer, None);
            assert_eq!("--fewer-1", value("switch-1"));
            assert_eq!("--fewer-2", value("switch-2"));
            assert_eq!("--fewer-3", value("switch-3"));
            assert_eq!("--fewer-4", value("switch-4"));
            assert_eq!("--fewer-5", value("switch-5"));
            for i in 6..20 {
                assert!(value(&format!("switch-{i}")).is_empty());
            }
        });
    }

    #[test]
    fn switches_from_command_line() {
        with_crash_keys(|| {
            // The command line keeps its switches in name order, then the arguments.
            let command_line = CommandLine::from_argv(["chrome", "--b=2", "--a", "file"]);
            set_switches_from_command_line(&command_line, None);
            assert_eq!("3", value("num-switches"));
            assert_eq!("--a", value("switch-1"));
            assert_eq!("--b=2", value("switch-2"));
            assert_eq!("file", value("switch-3"));
        });
    }

    #[test]
    fn filter_flags() {
        with_crash_keys(|| {
            let mut switches = argv(&["--not-boring-1", "--boring"]);
            // Include the max number of non-boring switches, to make sure that only the
            // switches actually included in the crash keys are counted.
            for i in 2..=15 {
                switches.push(format!("--not-boring-{i}"));
            }
            set_switches_from_argv(&switches, Some(is_boring_flag));

            // If the boring keys are filtered out, every single key should now be
            // not-boring.
            for i in 1..=15 {
                assert_eq!(format!("--not-boring-{i}"), value(&format!("switch-{i}")));
            }
        });
    }

    #[test]
    fn default_boring_switch() {
        assert!(is_default_boring_switch("--enable-features=Foo,Bar"));
        assert!(is_default_boring_switch("--enable-features"));
        assert!(is_default_boring_switch("--disable-features=Baz"));
        assert!(is_default_boring_switch("--disable-features"));
        assert!(is_default_boring_switch("--flag-switches-begin"));
        assert!(is_default_boring_switch("--flag-switches-end"));
        assert!(!is_default_boring_switch("--enable-features-foo"));
        assert!(!is_default_boring_switch("--not-boring"));
        assert!(!is_default_boring_switch("not-a-switch"));
        assert!(!is_default_boring_switch("--"));
    }

    #[test]
    fn printer_info_reset() {
        with_crash_keys(|| {
            // After the scoped value is dropped, the printer keys are reset.
            {
                let _keys = ScopedPrinterInfo::new(
                    "dummy-printer",
                    vec!["1".into(), "2".into(), "3".into(), "4".into()],
                );
                assert_eq!("1", value("prn-info-1"));
                assert_eq!("2", value("prn-info-2"));
                assert_eq!("3", value("prn-info-3"));
                assert_eq!("4", value("prn-info-4"));
            }
            assert!(value("prn-info-1").is_empty());
            assert!(value("prn-info-2").is_empty());
            assert!(value("prn-info-3").is_empty());
            assert!(value("prn-info-4").is_empty());
        });
    }

    #[test]
    fn printer_info_contains_semicolon() {
        with_crash_keys(|| {
            // Data with semicolons is not split between keys.
            let without_semicolon = "printer name";
            let with_semicolon = "CUPS version 1.2; OS version 3.4";
            let _keys = ScopedPrinterInfo::new(
                "dummy-printer",
                vec![without_semicolon.into(), with_semicolon.into()],
            );
            assert_eq!(without_semicolon, value("prn-info-1"));
            assert_eq!(with_semicolon, value("prn-info-2"));
            assert!(value("prn-info-3").is_empty());
            assert!(value("prn-info-4").is_empty());
        });
    }

    #[test]
    fn printer_info_no_data() {
        with_crash_keys(|| {
            // With no data, the printer name is used for one key.
            let printer_name = "dummy-printer";
            let _keys = ScopedPrinterInfo::new(printer_name, Vec::new());
            assert_eq!(printer_name, value("prn-info-1"));
            assert!(value("prn-info-2").is_empty());
            assert!(value("prn-info-3").is_empty());
            assert!(value("prn-info-4").is_empty());
        });
    }
}
