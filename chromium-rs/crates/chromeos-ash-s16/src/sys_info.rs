// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base::SysInfo` that these files use: the values of
//! `/etc/lsb-release` and whether the system is Chrome OS.

use chromium_base::strings::trim_ascii_whitespace;
use std::cell::RefCell;

thread_local! {
    /// The contents that this thread reads instead of the release file. It is
    /// set by tests, as the C++ `base::test::ScopedChromeOSVersionInfo` does.
    static LSB_RELEASE_OVERRIDE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Makes the release values of this thread come from `contents`, for tests.
#[cfg(test)]
pub fn set_lsb_release_for_test(contents: &str) {
    LSB_RELEASE_OVERRIDE.with(|override_contents| {
        *override_contents.borrow_mut() = Some(contents.to_string());
    });
}

/// The file that holds the release values.
const LSB_RELEASE_FILE: &str = "/etc/lsb-release";
/// The key with the name of the system.
const CHROME_OS_RELEASE_NAME_KEY: &str = "CHROMEOS_RELEASE_NAME";
/// The names that mean Chrome OS.
const CHROME_OS_RELEASE_NAMES: [&str; 2] = ["Chrome OS", "Chromium OS"];

/// Parses `KEY=VALUE` lines the way `ParseLsbRelease` does: the key and the
/// value are split at the first `=` and trimmed, and empty keys are skipped.
/// A later line with the same key replaces the earlier value.
pub fn parse_lsb_release(lsb_release: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for line in lsb_release.split('\n') {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = trim_ascii_whitespace(key);
        if key.is_empty() {
            continue;
        }
        let value = trim_ascii_whitespace(value).to_string();
        match pairs.iter_mut().find(|(existing, _)| existing == key) {
            Some(entry) => entry.1 = value,
            None => pairs.push((key.to_string(), value)),
        }
    }
    pairs
}

/// `base::SysInfo::GetLsbReleaseValue`, read from the file each time.
pub fn get_lsb_release_value(key: &str) -> Option<String> {
    let contents =
        match LSB_RELEASE_OVERRIDE.with(|override_contents| override_contents.borrow().clone()) {
            Some(contents) => contents,
            None => std::fs::read_to_string(LSB_RELEASE_FILE).ok()?,
        };
    parse_lsb_release(&contents)
        .into_iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value)
}

/// `base::SysInfo::IsRunningOnChromeOS`: the release name is a Chrome OS name.
pub fn is_running_on_chrome_os() -> bool {
    match get_lsb_release_value(CHROME_OS_RELEASE_NAME_KEY) {
        Some(name) => CHROME_OS_RELEASE_NAMES.contains(&name.as_str()),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lsb_release_trims_and_replaces() {
        let pairs = parse_lsb_release(" KEY = a=b \n\n=skip\nKEY=c\nNAME=Chrome OS");
        assert_eq!(
            pairs,
            vec![
                ("KEY".to_string(), "c".to_string()),
                ("NAME".to_string(), "Chrome OS".to_string()),
            ]
        );
    }
}
