// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/proto/device_classifier_util.cc`.
//!
//! The C++ builds the classifier once, from the operating system version and
//! the browser version, in a `base::NoDestructor` static. The system values
//! are read through [`ClassifierEnvironment`], and the first caller's values
//! are kept for the whole process, as the static is.

use std::sync::OnceLock;

use chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::DeviceClassifier;

use chromeos_ash_s37::enum_util::device_type_enum_to_string;

/// The system and browser values that the classifier is built from.
pub trait ClassifierEnvironment {
    /// `base::SysInfo::OperatingSystemVersionNumbers`: major, minor, bugfix.
    fn operating_system_version_numbers(&self) -> (i32, i32, i32);
    /// `version_info::GetVersion().components()`.
    fn version_components(&self) -> &[u32];
    /// `version_info::GetProductName()`.
    fn product_name(&self) -> &str;
}

static DEVICE_CLASSIFIER: OnceLock<DeviceClassifier> = OnceLock::new();

/// Builds the classifier from `environment`.
fn build_device_classifier(environment: &impl ClassifierEnvironment) -> DeviceClassifier {
    let mut classifier = DeviceClassifier::default();

    let (major_version, _minor_version, _bugfix_version) =
        environment.operating_system_version_numbers();
    classifier.device_os_version_code = Some(i64::from(major_version));
    classifier.device_type = Some(
        device_type_enum_to_string(
            chromium_proto::chromeos::ash::services::device_sync::proto::cryptauth_api::DeviceType::CHROME,
        )
        .to_string(),
    );

    if let Some(first) = environment.version_components().first() {
        classifier.device_software_version_code = Some(i64::from(*first));
    }

    classifier.device_software_package = Some(environment.product_name().to_string());

    classifier
}

/// Returns the device classifier. It is built on the first call, from
/// `environment`; later calls return the same value.
pub fn get_device_classifier(
    environment: &impl ClassifierEnvironment,
) -> &'static DeviceClassifier {
    DEVICE_CLASSIFIER.get_or_init(|| build_device_classifier(environment))
}
