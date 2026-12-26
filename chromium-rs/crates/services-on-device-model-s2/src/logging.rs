// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/ort/logging.{h,cc}`.
//!
//! The ONNX Runtime C API is taken as the trait [`OrtApi`]. Its opaque types
//! are associated types. `LOG(...)` is passed as the `log` callback, and the
//! switches are read from the [`CommandLine`] that the caller passes.
//!
//! The `OrtLoggingLevel` values are typed from memory. The ONNX Runtime header
//! is not in the source tree, so they were not compared with it.

use chromium_base::command_line::CommandLine;
use services_device_s3::ort_data_type::{ort_to_webnn_device_type, OrtHardwareDeviceType};
use services_webnn_s1::webnn_device_util::device_type_to_string;
use services_webnn_s1::webnn_switches::WEBNN_ORT_LOGGING_LEVEL;

/// `OrtLoggingLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrtLoggingLevel {
    Verbose,
    Info,
    Warning,
    Error,
    Fatal,
}

/// The part of the `OrtApi` function table that this file calls. Pointers that
/// ORT may return as null are `Option`.
pub trait OrtApi {
    /// `OrtKeyValuePairs`.
    type KeyValuePairs;
    /// `OrtEpDevice`.
    type EpDevice;
    /// `OrtHardwareDevice`.
    type HardwareDevice;

    /// `GetKeyValuePairs`: the `(key, value)` entries, in order.
    fn get_key_value_pairs(&self, pairs: &Self::KeyValuePairs) -> Vec<(String, String)>;
    /// `EpDevice_EpName`.
    fn ep_device_ep_name(&self, ep_device: &Self::EpDevice) -> String;
    /// `EpDevice_EpVendor`.
    fn ep_device_ep_vendor(&self, ep_device: &Self::EpDevice) -> String;
    /// `EpDevice_EpMetadata`.
    fn ep_device_ep_metadata<'a>(
        &self,
        ep_device: &'a Self::EpDevice,
    ) -> Option<&'a Self::KeyValuePairs>;
    /// `EpDevice_EpOptions`.
    fn ep_device_ep_options<'a>(
        &self,
        ep_device: &'a Self::EpDevice,
    ) -> Option<&'a Self::KeyValuePairs>;
    /// `EpDevice_Device`.
    fn ep_device_device<'a>(
        &self,
        ep_device: &'a Self::EpDevice,
    ) -> Option<&'a Self::HardwareDevice>;
    /// `HardwareDevice_Type`.
    fn hardware_device_type(&self, device: &Self::HardwareDevice) -> OrtHardwareDeviceType;
    /// `HardwareDevice_Vendor`.
    fn hardware_device_vendor(&self, device: &Self::HardwareDevice) -> String;
    /// `HardwareDevice_VendorId`.
    fn hardware_device_vendor_id(&self, device: &Self::HardwareDevice) -> u32;
    /// `HardwareDevice_DeviceId`.
    fn hardware_device_device_id(&self, device: &Self::HardwareDevice) -> u32;
    /// `HardwareDevice_Metadata`.
    fn hardware_device_metadata<'a>(
        &self,
        device: &'a Self::HardwareDevice,
    ) -> Option<&'a Self::KeyValuePairs>;
}

/// Converts the value of `kWebNNOrtLoggingLevel`. `None` if it is not one of the
/// five names.
fn string_to_ort_logging_level(logging_level: &str) -> Option<OrtLoggingLevel> {
    match logging_level {
        "VERBOSE" => Some(OrtLoggingLevel::Verbose),
        "INFO" => Some(OrtLoggingLevel::Info),
        "WARNING" => Some(OrtLoggingLevel::Warning),
        "ERROR" => Some(OrtLoggingLevel::Error),
        "FATAL" => Some(OrtLoggingLevel::Fatal),
        _ => None,
    }
}

/// Renders the entries as `{key: value, ...}`.
fn ort_key_value_pairs_to_string<A: OrtApi>(ort_api: &A, pairs: &A::KeyValuePairs) -> String {
    let entries: Vec<String> = ort_api
        .get_key_value_pairs(pairs)
        .into_iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect();
    format!("{{{}}}", entries.join(", "))
}

fn uint32_to_hex_string(value: u32) -> String {
    format!("0x{value:x}")
}

/// Returns the ORT logging level specified by the `kWebNNOrtLoggingLevel` switch
/// if valid; defaults to ERROR level if unset or unrecognized. An unrecognized
/// value is reported through `log` as a warning.
pub fn get_ort_logging_level(
    command_line: &CommandLine,
    log: &mut dyn FnMut(&str),
) -> OrtLoggingLevel {
    let mut ort_logging_level = OrtLoggingLevel::Error;
    if command_line.has_switch(WEBNN_ORT_LOGGING_LEVEL) {
        // GetSwitchValueASCII: a value that is not ASCII is read as empty.
        let switch_value = command_line.switch_value(WEBNN_ORT_LOGGING_LEVEL);
        let user_logging_level = if switch_value.is_ascii() {
            switch_value
        } else {
            ""
        };
        ort_logging_level = match string_to_ort_logging_level(user_logging_level) {
            Some(level) => level,
            None => {
                log(&format!(
                    "[WebNN] Unrecognized logging level: {user_logging_level}. Default ERROR level will be used."
                ));
                OrtLoggingLevel::Error
            }
        };
    }
    ort_logging_level
}

/// Returns whether the ORT logging level is INFO or VERBOSE.
pub fn is_ort_info_logging_enabled(command_line: &CommandLine, log: &mut dyn FnMut(&str)) -> bool {
    let ort_logging_level = get_ort_logging_level(command_line, log);
    ort_logging_level == OrtLoggingLevel::Verbose || ort_logging_level == OrtLoggingLevel::Info
}

/// Helper to log detailed info for a list of EP devices. Each line is passed to
/// `log`, which is `LOG(ERROR)`.
///
/// # Panics
///
/// Panics if an EP device, its metadata or options, or its hardware device is
/// null, as the `CHECK`s do.
pub fn log_ep_devices<A: OrtApi>(
    ort_api: &A,
    ep_devices: &[Option<&A::EpDevice>],
    prefix: &str,
    log: &mut dyn FnMut(&str),
) {
    for (i, ep_device) in ep_devices.iter().copied().enumerate() {
        let ep_device = ep_device.expect_check("ep_device");
        let mut ep_device_info = format!(
            "[WebNN] [INFO] {prefix} #{i}: {{ep_name: {}, ep_vendor: {}",
            ort_api.ep_device_ep_name(ep_device),
            ort_api.ep_device_ep_vendor(ep_device),
        );

        let ep_metadata = ort_api
            .ep_device_ep_metadata(ep_device)
            .expect_check("ep_metadata");
        ep_device_info.push_str(&format!(
            ", ep_metadata: {}",
            ort_key_value_pairs_to_string(ort_api, ep_metadata)
        ));

        let ep_options = ort_api
            .ep_device_ep_options(ep_device)
            .expect_check("ep_options");
        ep_device_info.push_str(&format!(
            ", ep_options: {}}}",
            ort_key_value_pairs_to_string(ort_api, ep_options)
        ));

        let hardware_device = ort_api
            .ep_device_device(ep_device)
            .expect_check("hardware_device");
        let device_type = ort_to_webnn_device_type(ort_api.hardware_device_type(hardware_device));
        ep_device_info.push_str(&format!(
            ", OrtHardwareDevice: {{type: {}, vendor: {}, vendor_id: {}, device_id: {}",
            device_type_to_string(device_type),
            ort_api.hardware_device_vendor(hardware_device),
            uint32_to_hex_string(ort_api.hardware_device_vendor_id(hardware_device)),
            uint32_to_hex_string(ort_api.hardware_device_device_id(hardware_device)),
        ));

        let device_metadata = ort_api
            .hardware_device_metadata(hardware_device)
            .expect_check("device_metadata");
        ep_device_info.push_str(&format!(
            ", device_metadata: {}}}",
            ort_key_value_pairs_to_string(ort_api, device_metadata)
        ));

        log(&ep_device_info);
    }
}

/// `CHECK(ptr)` for an optional pointer.
trait ExpectCheck<T> {
    fn expect_check(self, what: &str) -> T;
}

impl<T> ExpectCheck<T> for Option<T> {
    fn expect_check(self, what: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("CHECK failed: {what} is null"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;
    use services_webnn_s1::webnn_device_util::device_type_to_string;

    #[derive(Default)]
    struct FakeHardware {
        vendor: String,
        vendor_id: u32,
        device_id: u32,
        metadata: Option<Vec<(String, String)>>,
    }

    #[derive(Default)]
    struct FakeEp {
        name: String,
        vendor: String,
        metadata: Option<Vec<(String, String)>>,
        options: Option<Vec<(String, String)>>,
        device: Option<FakeHardware>,
    }

    struct FakeOrt;

    impl OrtApi for FakeOrt {
        type KeyValuePairs = Vec<(String, String)>;
        type EpDevice = FakeEp;
        type HardwareDevice = FakeHardware;

        fn get_key_value_pairs(&self, pairs: &Self::KeyValuePairs) -> Vec<(String, String)> {
            pairs.clone()
        }
        fn ep_device_ep_name(&self, ep_device: &FakeEp) -> String {
            ep_device.name.clone()
        }
        fn ep_device_ep_vendor(&self, ep_device: &FakeEp) -> String {
            ep_device.vendor.clone()
        }
        fn ep_device_ep_metadata<'a>(
            &self,
            ep_device: &'a FakeEp,
        ) -> Option<&'a Self::KeyValuePairs> {
            ep_device.metadata.as_ref()
        }
        fn ep_device_ep_options<'a>(
            &self,
            ep_device: &'a FakeEp,
        ) -> Option<&'a Self::KeyValuePairs> {
            ep_device.options.as_ref()
        }
        fn ep_device_device<'a>(&self, ep_device: &'a FakeEp) -> Option<&'a FakeHardware> {
            ep_device.device.as_ref()
        }
        fn hardware_device_type(&self, _device: &FakeHardware) -> OrtHardwareDeviceType {
            OrtHardwareDeviceType::GPU
        }
        fn hardware_device_vendor(&self, device: &FakeHardware) -> String {
            device.vendor.clone()
        }
        fn hardware_device_vendor_id(&self, device: &FakeHardware) -> u32 {
            device.vendor_id
        }
        fn hardware_device_device_id(&self, device: &FakeHardware) -> u32 {
            device.device_id
        }
        fn hardware_device_metadata<'a>(
            &self,
            device: &'a FakeHardware,
        ) -> Option<&'a Self::KeyValuePairs> {
            device.metadata.as_ref()
        }
    }

    #[test]
    fn logging_level_switch() {
        let mut messages = Vec::new();
        let mut log = |m: &str| messages.push(m.to_string());
        assert_eq!(
            get_ort_logging_level(&CommandLine::default(), &mut log),
            OrtLoggingLevel::Error
        );
        let line = CommandLine::from_argv(["chrome", "--webnn-ort-logging-level=INFO"]);
        assert_eq!(
            get_ort_logging_level(&line, &mut log),
            OrtLoggingLevel::Info
        );
        assert!(is_ort_info_logging_enabled(&line, &mut log));
        let line = CommandLine::from_argv(["chrome", "--webnn-ort-logging-level=bogus"]);
        assert_eq!(
            get_ort_logging_level(&line, &mut log),
            OrtLoggingLevel::Error
        );
        assert!(!is_ort_info_logging_enabled(&line, &mut log));
        assert_eq!(messages.len(), 2);
        // A value that is not ASCII is read as empty, as GetSwitchValueASCII does.
        let line = CommandLine::from_argv(["chrome", "--webnn-ort-logging-level=INFO\u{e9}"]);
        let mut non_ascii_messages = Vec::new();
        assert_eq!(
            get_ort_logging_level(&line, &mut |m: &str| non_ascii_messages.push(m.to_string())),
            OrtLoggingLevel::Error
        );
        assert_eq!(
            non_ascii_messages,
            vec![
                "[WebNN] Unrecognized logging level: . Default ERROR level will be used."
                    .to_string()
            ]
        );
    }

    #[test]
    fn hex_formatting_is_lowercase() {
        assert_eq!(uint32_to_hex_string(0x10DE), "0x10de");
        assert_eq!(uint32_to_hex_string(0), "0x0");
    }

    #[test]
    fn log_line_layout() {
        let ep = FakeEp {
            name: "CPU".to_string(),
            vendor: "V".to_string(),
            metadata: Some(vec![("a".to_string(), "1".to_string())]),
            options: Some(Vec::new()),
            device: Some(FakeHardware {
                vendor: "X".to_string(),
                vendor_id: 0x10de,
                device_id: 1,
                metadata: Some(Vec::new()),
            }),
        };
        let mut lines = Vec::new();
        log_ep_devices(&FakeOrt, &[Some(&ep)], "EP", &mut |l: &str| {
            lines.push(l.to_string())
        });
        let expected = format!(
            "[WebNN] [INFO] EP #0: {{ep_name: CPU, ep_vendor: V, ep_metadata: {{a: 1}}, ep_options: {{}}}}, OrtHardwareDevice: {{type: {}, vendor: X, vendor_id: 0x10de, device_id: 0x1, device_metadata: {{}}}}",
            device_type_to_string(Device::kGpu)
        );
        assert_eq!(lines, vec![expected]);
    }

    #[test]
    #[should_panic(expected = "CHECK failed")]
    fn null_ep_device_is_check_failure() {
        log_ep_devices(&FakeOrt, &[None], "EP", &mut |_: &str| {});
    }
}
