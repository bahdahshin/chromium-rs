// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/kiosk_oem_manifest_parser.h` and `.cc`.

use std::path::Path;

use chromium_base::value::{JsonOptions, Value};

// Keys of the manifest.
const ENTERPRISE_MANAGED: &str = "enterprise_managed";
const ALLOW_RESET: &str = "can_exit_enrollment";
const DEVICE_REQUISITION: &str = "device_requisition";
const KEYBOARD_DRIVEN_OOBE: &str = "keyboard_driven_oobe";

/// The kiosk OEM manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Whether the OOBE flow must enforce enterprise enrollment.
    pub enterprise_managed: bool,
    /// Whether the user can exit enterprise enrollment during OOBE.
    pub can_exit_enrollment: bool,
    /// The intended purpose of the device. It is passed through to enterprise
    /// enrollment.
    pub device_requisition: String,
    /// Whether the OOBE flow is adapted for keyboard use.
    pub keyboard_driven_oobe: bool,
}

impl Default for Manifest {
    /// The defaults of the C++ constructor. `can_exit_enrollment` is true.
    fn default() -> Self {
        Self {
            enterprise_managed: false,
            can_exit_enrollment: true,
            device_requisition: String::new(),
            keyboard_driven_oobe: false,
        }
    }
}

/// Parser for the manifest files of app kiosks. It has only static functions.
pub struct KioskOemManifestParser;

impl KioskOemManifestParser {
    /// Loads the manifest from `kiosk_oem_file`. Returns true if the manifest was
    /// found and parsed.
    ///
    /// `device_requisition` and `keyboard_driven_oobe` are set when they are in the
    /// file, even if the file is then rejected for a missing `enterprise_managed` or
    /// `can_exit_enrollment`. This is as in C++.
    pub fn load(kiosk_oem_file: &Path, manifest: &mut Manifest) -> bool {
        // The file must be UTF-8. A file that cannot be read or decoded is rejected.
        let Ok(text) = std::fs::read_to_string(kiosk_oem_file) else {
            return false;
        };
        // `JSONFileValueDeserializer` uses JSON_PARSE_CHROMIUM_EXTENSIONS by default,
        // so comments and \x escapes are accepted.
        let Some(value) = Value::from_json_with(&text, JsonOptions::CHROMIUM_EXTENSIONS) else {
            return false;
        };
        let Some(value_dict) = value.as_dict() else {
            return false;
        };

        if let Some(requisition) = value_dict.get(DEVICE_REQUISITION).and_then(Value::as_str) {
            manifest.device_requisition = requisition.to_string();
        }
        if let Some(keyboard_driven) = value_dict
            .get(KEYBOARD_DRIVEN_OOBE)
            .and_then(Value::as_bool)
        {
            manifest.keyboard_driven_oobe = keyboard_driven;
        }
        let Some(enterprise_managed) = value_dict.get(ENTERPRISE_MANAGED).and_then(Value::as_bool)
        else {
            return false;
        };
        manifest.enterprise_managed = enterprise_managed;
        let Some(can_exit_enrollment) = value_dict.get(ALLOW_RESET).and_then(Value::as_bool) else {
            return false;
        };
        manifest.can_exit_enrollment = can_exit_enrollment;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test of `kiosk_oem_manifest_parser_unittest.cc`. Its data file,
    /// `app_mode/kiosk_manifest/kiosk_manifest.json`, is not in the source tree,
    /// so this test writes a file with the values the C++ test expects.
    #[test]
    fn load_test() {
        // The file is written inside the crate folder and removed after the test.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "kiosk_oem_manifest_parser_test_{}.json",
            std::process::id()
        ));
        std::fs::write(
            &path,
            r#"{
                "enterprise_managed": true,
                "can_exit_enrollment": false,
                "keyboard_driven_oobe": true,
                "device_requisition": "test"
            }"#,
        )
        .expect("the temporary file is written");

        let mut manifest = Manifest::default();
        let loaded = KioskOemManifestParser::load(&path, &mut manifest);
        let _ = std::fs::remove_file(&path);

        assert!(loaded);
        assert!(manifest.enterprise_managed);
        assert!(!manifest.can_exit_enrollment);
        assert!(manifest.keyboard_driven_oobe);
        assert_eq!("test", manifest.device_requisition);
    }

    /// `JSONFileValueDeserializer` reads with the Chromium extensions, so a
    /// manifest with a comment is accepted.
    #[test]
    fn load_accepts_chromium_json_extensions() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "kiosk_oem_manifest_parser_ext_test_{}.json",
            std::process::id()
        ));
        std::fs::write(
            &path,
            "// OEM manifest\n{\"enterprise_managed\": false, /* note */ \"can_exit_enrollment\": true}",
        )
        .expect("the temporary file is written");

        let mut manifest = Manifest::default();
        let loaded = KioskOemManifestParser::load(&path, &mut manifest);
        let _ = std::fs::remove_file(&path);

        assert!(loaded);
        assert!(!manifest.enterprise_managed);
        assert!(manifest.can_exit_enrollment);
    }

    #[test]
    fn defaults_match_the_constructor() {
        let manifest = Manifest::default();
        assert!(!manifest.enterprise_managed);
        assert!(manifest.can_exit_enrollment);
        assert!(manifest.device_requisition.is_empty());
        assert!(!manifest.keyboard_driven_oobe);
    }
}
