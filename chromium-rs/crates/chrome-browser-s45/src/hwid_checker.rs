// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/hwid_checker.{h,cc}`.
//!
//! The RE2 patterns of the C++ are written out by hand: every pattern is a
//! fixed shape, so each one becomes a byte-level check with the same accepted
//! strings.

use chromium_base::strings::trim_ascii_whitespace;

/// `system::kHardwareClassKey` of `statistics_provider.h`.
pub const HARDWARE_CLASS_KEY: &str = "hardware_class";
/// `system::kIsVmKey` of `statistics_provider.h`.
pub const IS_VM_KEY: &str = "is_vm";
/// `system::kIsVmValueTrue` of `statistics_provider.h`.
pub const IS_VM_VALUE_TRUE: &str = "1";
/// `switches::kForceHWIDCheckResultForTest` of `ash_switches.h`.
pub const FORCE_HWID_CHECK_RESULT_FOR_TEST_SWITCH: &str = "force-hwid-check-result-for-test";
/// `::switches::kTestType` of `content_switches.h`.
pub const TEST_TYPE_SWITCH: &str = "test-type";

const BASE8_ALPHABET: &[u8] = b"23456789";
const BASE32_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The CRC-32 of zlib (`crc32(0, data, len)`): reflected polynomial
/// 0xEDB88320, initial value and final xor 0xFFFFFFFF.
fn calculate_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// `CalculateHWIDv2Checksum`: the four least significant decimal digits of
/// the CRC-32, zero padded.
fn calculate_hwid_v2_checksum(data: &[u8]) -> String {
    let crc = calculate_crc32(data);
    format!("{:04}", crc % 10000)
}

/// `IsCorrectHWIDv2`: the pattern `([\s\S]*) (\d{4})` matches the whole
/// string. The body is everything before the last space, and the checksum is
/// the four ASCII digits after it.
fn is_correct_hwid_v2(hwid: &str) -> bool {
    let bytes = hwid.as_bytes();
    let len = bytes.len();
    if len < 5 || bytes[len - 5] != b' ' {
        return false;
    }
    let checksum = &bytes[len - 4..];
    if !checksum.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let body = &bytes[..len - 5];
    calculate_hwid_v2_checksum(body).as_bytes() == checksum
}

/// `IsExceptionalHWID`: `PartialMatch("^(SPRING [A-D])|(FALCO A)")`. The
/// `^` binds only to the first alternative.
fn is_exceptional_hwid(hwid: &str) -> bool {
    let bytes = hwid.as_bytes();
    let spring =
        bytes.len() >= 8 && bytes.starts_with(b"SPRING ") && matches!(bytes[7], b'A'..=b'D');
    spring || hwid.contains("FALCO A")
}

/// `CalculateExceptionalHWIDChecksum`: two characters from the Base32
/// alphabet, made of the 10 least significant bits of the CRC-32.
fn calculate_exceptional_hwid_checksum(data: &[u8]) -> String {
    let crc = calculate_crc32(data);
    let first = BASE32_ALPHABET[((crc >> 5) & 0x1f) as usize];
    let second = BASE32_ALPHABET[(crc & 0x1f) as usize];
    String::from_utf8_lossy(&[first, second]).into_owned()
}

/// Whether `text` is one or more of `[A-Z0-9]`.
fn is_upper_alnum_run(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Whether `text` is `(?:[A-Z2-7]{4}-)*[A-Z2-7]{1,4}`.
fn is_bom_group(text: &str) -> bool {
    let is_char = |b: u8| b.is_ascii_uppercase() || matches!(b, b'2'..=b'7');
    let mut segments = text.split('-').peekable();
    while let Some(segment) = segments.next() {
        let bytes = segment.as_bytes();
        let last = segments.peek().is_none();
        let length_ok = if last {
            (1..=4).contains(&bytes.len())
        } else {
            bytes.len() == 4
        };
        if !length_ok || !bytes.iter().all(|&b| is_char(b)) {
            return false;
        }
    }
    true
}

/// `IsCorrectExceptionalHWID`.
fn is_correct_exceptional_hwid(hwid: &str) -> bool {
    if !is_exceptional_hwid(hwid) {
        return false;
    }
    // `[A-Z0-9]+ ((?:[A-Z2-7]{4}-)*[A-Z2-7]{1,4})`, with the group captured.
    let Some((board, bom)) = hwid.split_once(' ') else {
        return false;
    };
    if !is_upper_alnum_run(board) || !is_bom_group(bom) {
        return false;
    }
    if bom.len() < 2 {
        return false;
    }
    let without_dashes: String = hwid.chars().filter(|&c| c != '-').collect();
    let split = without_dashes.len() - 2;
    let (not_checksum, checksum) = without_dashes.split_at(split);
    calculate_exceptional_hwid_checksum(not_checksum.as_bytes()) == checksum
}

/// `CalculateHWIDv3Checksum`: one character of the Base8 alphabet and one of
/// the Base32 alphabet, made of the 8 least significant bits of the CRC-32.
fn calculate_hwid_v3_checksum(data: &[u8]) -> String {
    let crc = calculate_crc32(data);
    let first = BASE8_ALPHABET[((crc >> 5) & 0x7) as usize];
    let second = BASE32_ALPHABET[(crc & 0x1f) as usize];
    String::from_utf8_lossy(&[first, second]).into_owned()
}

/// `RE2` `[-A-Z0-9]+`.
fn is_hwid_model(part: &str) -> bool {
    !part.is_empty()
        && part
            .bytes()
            .all(|b| b == b'-' || b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// `RE2` `(?:[[:xdigit:]]+-)+[[:xdigit:]]+`: at least two hexadecimal fields
/// separated by dashes.
fn is_configless_field(part: &str) -> bool {
    let fields: Vec<&str> = part.split('-').collect();
    fields.len() >= 2
        && fields
            .iter()
            .all(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `RE2` `(?:[A-Z2-7][2-9][A-Z2-7]-)*[A-Z2-7][2-9][A-Z2-7]`: dash-separated
/// groups of three characters.
fn is_component_and_checksum(part: &str) -> bool {
    part.split('-').all(|group| {
        let bytes = group.as_bytes();
        bytes.len() == 3
            && (bytes[0].is_ascii_uppercase() || matches!(bytes[0], b'2'..=b'7'))
            && matches!(bytes[1], b'2'..=b'9')
            && (bytes[2].is_ascii_uppercase() || matches!(bytes[2], b'2'..=b'7'))
    })
}

/// `IsCorrectHWIDv3`.
fn is_correct_hwid_v3(hwid: &str) -> bool {
    if is_exceptional_hwid(hwid) {
        return false;
    }

    // HWIDv3 format:
    //   <MODEL>[-<RLZ>] [CONFIGLESS] <COMPONENT><CHECKSUM>
    // Fields in [] are optional.
    //
    // base::SplitString with SPLIT_WANT_ALL and TRIM_WHITESPACE. Empty input
    // gives one empty part, which is rejected below like an empty list.
    let mut parts: Vec<String> = hwid
        .split(' ')
        .map(|part| trim_ascii_whitespace(part).to_string())
        .collect();

    let component_field_index = match parts.len() {
        2 => {
            if !is_hwid_model(&parts[0]) || !is_component_and_checksum(&parts[1]) {
                return false;
            }
            1
        }
        3 => {
            if !is_hwid_model(&parts[0])
                || !is_configless_field(&parts[1])
                || !is_component_and_checksum(&parts[2])
            {
                return false;
            }
            2
        }
        _ => return false,
    };

    // Modify component_field before computing checksum.
    let component_field = &parts[component_field_index];
    // Last 2 characters are checksum.
    let split = component_field.len() - 2;
    let checksum = component_field[split..].to_string();
    // When computing checksum, "-" is removed from component field.
    let stripped: String = component_field[..split]
        .chars()
        .filter(|&c| c != '-')
        .collect();
    parts[component_field_index] = stripped;

    // Construct not_checksum to compute checksum.
    let not_checksum = parts.join(" ");
    calculate_hwid_v3_checksum(not_checksum.as_bytes()) == checksum
}

/// `IsHWIDCorrect`: whether `hwid` has a correct HWIDv2, exceptional or
/// HWIDv3 format and checksum.
#[must_use]
pub fn is_hwid_correct(hwid: &str) -> bool {
    is_correct_hwid_v2(hwid) || is_correct_exceptional_hwid(hwid) || is_correct_hwid_v3(hwid)
}

/// The machine state that `IsMachineHWIDCorrect` reads. The C++ reads the
/// command line, `base::SysInfo` and `system::StatisticsProvider`.
pub trait MachineHwidEnvironment {
    /// The value of the `force-hwid-check-result-for-test` switch, or `None`
    /// when the switch is absent.
    fn force_hwid_check_result_for_test(&self) -> Option<String>;
    /// Whether the `test-type` switch is present.
    fn has_test_type_switch(&self) -> bool;
    /// `base::SysInfo::IsRunningOnChromeOS()`.
    fn is_running_on_chromeos(&self) -> bool;
    /// `StatisticsProvider::IsRunningOnVm()`.
    fn is_running_on_vm(&self) -> bool;
    /// `StatisticsProvider::GetMachineStatistic(kHardwareClassKey)`.
    fn hardware_class(&self) -> Option<String>;
    /// Whether the build is a Google Chrome build (`GOOGLE_CHROME_BRANDING`).
    fn google_chrome_branding(&self) -> bool;
}

/// `IsMachineHWIDCorrect`.
///
/// # Panics
///
/// Panics when the `force-hwid-check-result-for-test` switch has a value other
/// than `failure` or `success`, like the `NOTREACHED()` of the C++.
#[must_use]
pub fn is_machine_hwid_correct(env: &dyn MachineHwidEnvironment) -> bool {
    if let Some(check_result) = env.force_hwid_check_result_for_test() {
        match check_result.as_str() {
            "failure" => return false,
            "success" => return true,
            _ => panic!("Wrong {FORCE_HWID_CHECK_RESULT_FOR_TEST_SWITCH} value: {check_result}"),
        }
    }
    if !env.google_chrome_branding() {
        return true;
    }
    if env.has_test_type_switch() {
        return true;
    }
    if !env.is_running_on_chromeos() {
        return true;
    }
    if env.is_running_on_vm() {
        return true;
    }
    let Some(hwid) = env.hardware_class() else {
        return false;
    };
    is_hwid_correct(&hwid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A command line, Chrome OS flag and statistics table for the tests.
    #[derive(Default)]
    struct FakeEnvironment {
        force_result: Option<String>,
        test_type: bool,
        chromeos: bool,
        branded: bool,
        statistics: HashMap<String, String>,
    }

    impl FakeEnvironment {
        fn branded() -> Self {
            Self {
                branded: true,
                ..Self::default()
            }
        }

        fn set(&mut self, key: &str, value: &str) {
            self.statistics.insert(key.to_string(), value.to_string());
        }

        fn clear(&mut self, key: &str) {
            self.statistics.remove(key);
        }
    }

    impl MachineHwidEnvironment for FakeEnvironment {
        fn force_hwid_check_result_for_test(&self) -> Option<String> {
            self.force_result.clone()
        }
        fn has_test_type_switch(&self) -> bool {
            self.test_type
        }
        fn is_running_on_chromeos(&self) -> bool {
            self.chromeos
        }
        fn is_running_on_vm(&self) -> bool {
            self.statistics.get(IS_VM_KEY).map(String::as_str) == Some(IS_VM_VALUE_TRUE)
        }
        fn hardware_class(&self) -> Option<String> {
            self.statistics.get(HARDWARE_CLASS_KEY).cloned()
        }
        fn google_chrome_branding(&self) -> bool {
            self.branded
        }
    }

    #[test]
    fn crc32_matches_zlib_check_value() {
        assert_eq!(calculate_crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(calculate_crc32(b""), 0);
    }

    #[test]
    fn empty_hwid() {
        assert!(!is_hwid_correct(""));
    }

    #[test]
    fn hwid_v2() {
        assert!(is_hwid_correct("SOME DATA 7861"));
        assert!(!is_hwid_correct("SOME DATA 7861 "));
        assert!(!is_hwid_correct("SOME DATA 786 1"));
        assert!(!is_hwid_correct("SOME DATA 786"));
        assert!(!is_hwid_correct("SOME DATA7861"));
    }

    #[test]
    fn exceptional_hwid() {
        assert!(is_hwid_correct("SPRING A7N3-BJKQ-E"));
        assert!(is_hwid_correct("SPRING A7N3-BJKK-3K"));
        assert!(is_hwid_correct("SPRING A7N3-BJKK-2GI"));
        assert!(is_hwid_correct("SPRING A7N3-BJKK-2MRO"));
        assert!(is_hwid_correct("SPRING A7N3-BJKK-2MDG-V"));
        assert!(is_hwid_correct("SPRING DAKB-NM"));
        assert!(is_hwid_correct("FALCO APOM-3"));

        // Not exceptions.
        assert!(!is_hwid_correct("SPRING 3A7N-BJKZ-F"));
        assert!(!is_hwid_correct("SPRING LA7N-BJK7-H"));
        assert!(!is_hwid_correct("FALCO BPO6-C"));

        // Degenerate cases.
        assert!(!is_hwid_correct("SPRING"));
        assert!(!is_hwid_correct("SPRING "));
        assert!(!is_hwid_correct("SPRING KD"));
        assert!(!is_hwid_correct("SPRING T7"));

        // No board name.
        assert!(!is_hwid_correct(" CA7N-BJKV-T"));
        assert!(!is_hwid_correct("CA7N-BJKH-S"));

        // Excess fields.
        assert!(!is_hwid_correct("SPRING WINTER CA7N-BJK7-T"));
        assert!(!is_hwid_correct("SPRING CA7N-BJKN-D WINTER"));

        // Incorrect BOM format.
        assert!(!is_hwid_correct("SPRING CA7-NBJK-YO"));
        assert!(!is_hwid_correct("SPRING CA-7NBJ-KYO"));
        assert!(!is_hwid_correct("SPRING -CA7N-BJKY-O"));
        assert!(!is_hwid_correct("SPRING CA7N-BJKK-FS-UN"));

        // Incorrect characters.
        assert!(!is_hwid_correct("SPRING CA9N-BJKL-P"));
        assert!(!is_hwid_correct("SPRING CA7N-B0KT-S"));
        assert!(!is_hwid_correct("SPrING CA7N-BJKH-W"));

        // Random changes.
        assert!(!is_hwid_correct("SPRUNG CA7N-BJKY-O"));
        assert!(!is_hwid_correct("SPRING CA7N-8JKY-O"));
        assert!(!is_hwid_correct("SPRING CA7N-BJSY-O"));
        assert!(!is_hwid_correct("SPRINGS CA7N-BJKY-O"));
        assert!(!is_hwid_correct("SPRING CA7N-BJKM-L"));
        assert!(!is_hwid_correct("SPRINGXCA7N-BJKZ-F"));
    }

    #[test]
    fn hwid_v3() {
        assert!(is_hwid_correct("SPRING E2B-C3D-E8X"));
        assert!(is_hwid_correct("SPRING E2B-C3D-E8X-D8J"));
        assert!(is_hwid_correct("FALCO B67-36Y"));
        // New HWIDv3 extended format.
        assert!(is_hwid_correct(
            "SARIEN-MCOO 0-20-1DC-180 B2B-A6J-23P-43A-B2L-A7I"
        ));
        assert!(is_hwid_correct("SPRING-ZZCR E2B-C3D-E8Z"));

        // Exceptions.
        assert!(!is_hwid_correct("SPRING D2B-C3D-E5D"));
        assert!(!is_hwid_correct("SPRING A2B-C3D-E8X-D7T"));
        assert!(!is_hwid_correct("FALCO A67-35W"));

        // Degenerate cases.
        assert!(!is_hwid_correct("SPRING"));
        assert!(!is_hwid_correct("SPRING "));
        assert!(is_hwid_correct("SPRING Z34"));

        // No board name.
        assert!(!is_hwid_correct(" C7N-J3V-T4J"));
        assert!(!is_hwid_correct("C7N-J3V-T2I"));

        // Excess fields.
        assert!(!is_hwid_correct("SPRING WINTER E2B-C3D-E3K"));
        assert!(!is_hwid_correct("SPRING E2B-C3D-E72 WINTER"));

        // Incorrect BOM format.
        assert!(!is_hwid_correct("SPRING E2BC3D-E8X"));
        assert!(!is_hwid_correct("SPRING E2-B-C3D-E8X"));
        assert!(!is_hwid_correct("SPRING E2B-C3D-E8X-"));
        assert!(!is_hwid_correct("SPRING E2B-C3D-E85-Y"));

        // Incorrect characters.
        assert!(!is_hwid_correct("SPrING E2B-C3D-E3P"));
        assert!(!is_hwid_correct("SPRING EAB-C3D-E7Y"));
        assert!(!is_hwid_correct("SPRING E2B-C1D-E3W"));
        assert!(!is_hwid_correct("SPRING E28-C3D-E7Z"));

        // Random changes.
        assert!(!is_hwid_correct("SPRING E2L-C3D-E8X"));
        assert!(!is_hwid_correct("SPRING E2B-C3D-X8X"));
        assert!(!is_hwid_correct("SPRINGZE2B-C3D-E8X"));
        assert!(!is_hwid_correct("SPRMNG E2B-C3D-E8X"));
        assert!(!is_hwid_correct("SPRING E2B-C3D-EIX"));
        assert!(!is_hwid_correct("SPRING-ZZCR E2B-C3D-E8X"));
    }

    #[test]
    fn known_hwids() {
        assert!(is_hwid_correct("DELL HORIZON MAGENTA 8992"));
        assert!(!is_hwid_correct("DELL HORIZ0N MAGENTA 8992"));

        assert!(is_hwid_correct("DELL HORIZON MAGENTA DVT 4770"));
        assert!(!is_hwid_correct("DELL MAGENTA HORIZON DVT 4770"));

        assert!(is_hwid_correct("SAMS ALEX GAMMA DVT 9247"));
        assert!(!is_hwid_correct("SAMS ALPX GAMMA DVT 9247"));

        // New HWIDv3 extended format.
        assert!(is_hwid_correct(
            "SARIEN-MCOO 0-20-1DC-180 B2B-A6J-23P-43A-B2L-A7I"
        ));
    }

    #[test]
    fn test_switch() {
        // GIVEN test switch is active.
        let mut env = FakeEnvironment::branded();
        env.test_type = true;
        // THEN IsMachineHWIDCorrect() is always true.
        assert!(is_machine_hwid_correct(&env));
        env.chromeos = true;
        assert!(is_machine_hwid_correct(&env));
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");
        assert!(is_machine_hwid_correct(&env));
        env.clear(HARDWARE_CLASS_KEY);
        assert!(is_machine_hwid_correct(&env));
    }

    #[test]
    fn not_on_chrome_os() {
        // GIVEN the OS is not Chrome OS.
        let mut env = FakeEnvironment::branded();
        // THEN IsMachineHWIDCorrect() is always true.
        assert!(is_machine_hwid_correct(&env));
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");
        assert!(is_machine_hwid_correct(&env));
        env.clear(HARDWARE_CLASS_KEY);
        assert!(is_machine_hwid_correct(&env));
    }

    #[test]
    fn on_cros_no_hwid() {
        // GIVEN the OS is Chrome OS and the HWID is not present.
        let mut env = FakeEnvironment::branded();
        env.chromeos = true;
        env.clear(HARDWARE_CLASS_KEY);

        // WHEN Chrome OS is running in a VM.
        env.set(IS_VM_KEY, IS_VM_VALUE_TRUE);
        // THEN IsMachineHWIDCorrect() is true.
        assert!(is_machine_hwid_correct(&env));
        // WHEN Chrome OS is not running in a VM.
        env.clear(IS_VM_KEY);
        // THEN IsMachineHWIDCorrect() is always false.
        assert!(!is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, "0");
        assert!(!is_machine_hwid_correct(&env));
    }

    #[test]
    fn valid_hwid() {
        // GIVEN the HWID is valid.
        let mut env = FakeEnvironment::branded();
        env.chromeos = true;
        env.set(HARDWARE_CLASS_KEY, "DELL HORIZON MAGENTA DVT 4770");

        // THEN IsMachineHWIDCorrect() is always true.
        assert!(is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, "0");
        assert!(is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, IS_VM_VALUE_TRUE);
        assert!(is_machine_hwid_correct(&env));
    }

    #[test]
    fn in_vm() {
        // GIVEN kIsVmKey is kIsVmValueTrue and the OS is Chrome OS.
        let mut env = FakeEnvironment::branded();
        env.set(IS_VM_KEY, IS_VM_VALUE_TRUE);
        env.chromeos = true;
        // THEN IsMachineHWIDCorrect() is always true.
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");
        assert!(is_machine_hwid_correct(&env));
        env.set(HARDWARE_CLASS_KEY, "");
        assert!(is_machine_hwid_correct(&env));
        env.set(HARDWARE_CLASS_KEY, "DELL HORIZON MAGENTA DVT 4770");
        assert!(is_machine_hwid_correct(&env));
        env.clear(HARDWARE_CLASS_KEY);
        assert!(is_machine_hwid_correct(&env));
    }

    #[test]
    fn invalid_hwid_in_vm_not_true() {
        // GIVEN the OS is Chrome OS and the HWID is invalid.
        let mut env = FakeEnvironment::branded();
        env.chromeos = true;
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");

        // GIVEN kIsVmKey is anything but kIsVmValueTrue.
        // THEN IsMachineHWIDCorrect() is always false.
        env.set(IS_VM_KEY, "0");
        assert!(!is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, "INVALID_VM_KEY");
        assert!(!is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, "(error)");
        assert!(!is_machine_hwid_correct(&env));
        env.set(IS_VM_KEY, "");
        assert!(!is_machine_hwid_correct(&env));
        env.clear(IS_VM_KEY);
        assert!(!is_machine_hwid_correct(&env));
    }

    #[test]
    fn force_result_switch() {
        let mut env = FakeEnvironment::branded();
        env.chromeos = true;
        env.set(HARDWARE_CLASS_KEY, "DELL HORIZON MAGENTA DVT 4770");
        env.force_result = Some("failure".to_string());
        assert!(!is_machine_hwid_correct(&env));
        env.force_result = Some("success".to_string());
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");
        assert!(is_machine_hwid_correct(&env));
    }

    #[test]
    #[should_panic(expected = "Wrong force-hwid-check-result-for-test value: maybe")]
    fn force_result_switch_with_other_value_panics() {
        let mut env = FakeEnvironment::branded();
        env.force_result = Some("maybe".to_string());
        let _ = is_machine_hwid_correct(&env);
    }

    #[test]
    fn non_google_build() {
        // GIVEN this is not a Google build.
        let mut env = FakeEnvironment {
            chromeos: true,
            ..Default::default()
        };
        env.set(HARDWARE_CLASS_KEY, "INVALID_HWID");
        // THEN IsMachineHWIDCorrect() is always true.
        assert!(is_machine_hwid_correct(&env));
    }
}
