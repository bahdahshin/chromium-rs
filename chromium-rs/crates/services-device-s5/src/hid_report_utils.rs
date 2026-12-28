// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/hid/hid_report_utils.h` and
//! `hid_report_utils.cc`.

use chromium_mojom::services::device::public::mojom::hid as mojom;
use services_device_s2::hid_report_type::HidReportType;

/// Returns the report descriptions of `collection` for `report_type`.
fn reports_for_type(
    collection: &mojom::HidCollectionInfo,
    report_type: HidReportType,
) -> &[mojom::HidReportDescription] {
    match report_type {
        HidReportType::Input => &collection.input_reports,
        HidReportType::Output => &collection.output_reports,
        HidReportType::Feature => &collection.feature_reports,
    }
}

/// Returns true if the report with `report_id` is in `reports`.
fn reports_contain(reports: &[mojom::HidReportDescription], report_id: u8) -> bool {
    reports.iter().any(|report| report.report_id == report_id)
}

/// Returns true if `collection` contains a report with ID `report_id` of
/// `report_type`.
pub fn collection_contains_report(
    collection: &mojom::HidCollectionInfo,
    report_id: u8,
    report_type: HidReportType,
) -> bool {
    reports_contain(reports_for_type(collection, report_type), report_id)
}

/// Indicates whether reports of type `report_type` that appear in a top-level
/// collection with usage `hid_usage_and_page` should be blocked.
pub fn is_always_protected(
    hid_usage_and_page: &mojom::HidUsageAndPage,
    report_type: HidReportType,
) -> bool {
    let usage = hid_usage_and_page.usage;
    let usage_page = hid_usage_and_page.usage_page;

    if usage_page == mojom::kPageKeyboard {
        return true;
    }
    if usage_page != mojom::kPageGenericDesktop {
        return false;
    }
    if usage == mojom::kGenericDesktopPointer
        || usage == mojom::kGenericDesktopMouse
        || usage == mojom::kGenericDesktopKeyboard
        || usage == mojom::kGenericDesktopKeypad
    {
        return report_type != HidReportType::Feature;
    }
    if (mojom::kGenericDesktopSystemControl..=mojom::kGenericDesktopSystemWarmRestart)
        .contains(&usage)
    {
        return true;
    }
    if (mojom::kGenericDesktopSystemDock..=mojom::kGenericDesktopSystemDisplaySwap).contains(&usage)
    {
        return true;
    }
    false
}

/// Returns true if `collection` contains any unprotected reports, or false if
/// all its reports are always protected.
pub fn collection_has_unprotected_reports(collection: &mojom::HidCollectionInfo) -> bool {
    [
        HidReportType::Input,
        HidReportType::Output,
        HidReportType::Feature,
    ]
    .into_iter()
    .any(|report_type| {
        !reports_for_type(collection, report_type).is_empty()
            && !is_always_protected(&collection.usage, report_type)
    })
}

/// Returns the collection in `device` containing a report with ID `report_id`
/// and type `report_type`, or `None` if there is no matching report.
pub fn find_collection_with_report(
    device: &mojom::HidDeviceInfo,
    report_id: u8,
    report_type: HidReportType,
) -> Option<&mojom::HidCollectionInfo> {
    if !device.has_report_id {
        // `report_id` must be zero if the device does not use numbered
        // reports.
        if report_id != 0 {
            return None;
        }
        // Return the first collection with a report of type `report_type`, or
        // `None` if there is no report of that type.
        return device
            .collections
            .iter()
            .find(|collection| !reports_for_type(collection, report_type).is_empty());
    }

    // `report_id` must be non-zero if the device uses numbered reports.
    if report_id == 0 {
        return None;
    }
    // Return the collection containing a report with `report_id` and type
    // `report_type`, or `None` if it is not in any collection.
    device
        .collections
        .iter()
        .find(|collection| collection_contains_report(collection, report_id, report_type))
}

/// Returns true if `collection` or any of its nested application collections
/// contains a report with ID `report_id` of `report_type` and has a usage that
/// is always protected for that report type.
pub fn has_report_in_always_protected_collection(
    collection: &mojom::HidCollectionInfo,
    report_id: u8,
    report_type: HidReportType,
) -> bool {
    if !collection_contains_report(collection, report_id, report_type) {
        return false;
    }
    if collection.collection_type == mojom::kHIDCollectionTypeApplication
        && is_always_protected(&collection.usage, report_type)
    {
        return true;
    }
    collection
        .children
        .iter()
        .any(|child| has_report_in_always_protected_collection(child, report_id, report_type))
}

/// Returns true if `collection` or any of its nested application collections
/// contains a report with ID `report_id` of `report_type` and has the given
/// `usage_page`.
pub fn has_report_in_collection_with_usage_page(
    collection: &mojom::HidCollectionInfo,
    report_id: u8,
    report_type: HidReportType,
    usage_page: u16,
) -> bool {
    if !collection_contains_report(collection, report_id, report_type) {
        return false;
    }
    if collection.collection_type == mojom::kHIDCollectionTypeApplication
        && collection.usage.usage_page == usage_page
    {
        return true;
    }
    collection.children.iter().any(|child| {
        has_report_in_collection_with_usage_page(child, report_id, report_type, usage_page)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(report_id: u8) -> mojom::HidReportDescription {
        mojom::HidReportDescription {
            report_id,
            items: Vec::new(),
        }
    }

    fn usage(usage: u16, usage_page: u16) -> mojom::HidUsageAndPage {
        mojom::HidUsageAndPage { usage, usage_page }
    }

    #[test]
    fn keyboard_reports_are_always_protected() {
        let keyboard = usage(0x01, mojom::kPageKeyboard);
        assert!(is_always_protected(&keyboard, HidReportType::Feature));
        assert!(is_always_protected(&keyboard, HidReportType::Input));
    }

    #[test]
    fn mouse_feature_reports_are_not_always_protected() {
        let mouse = usage(mojom::kGenericDesktopMouse, mojom::kPageGenericDesktop);
        assert!(is_always_protected(&mouse, HidReportType::Input));
        assert!(!is_always_protected(&mouse, HidReportType::Feature));
    }

    #[test]
    fn system_control_range_is_always_protected() {
        let system = usage(
            mojom::kGenericDesktopSystemControl,
            mojom::kPageGenericDesktop,
        );
        assert!(is_always_protected(&system, HidReportType::Output));
        let other = usage(0x7F, mojom::kPageGenericDesktop);
        assert!(!is_always_protected(&other, HidReportType::Output));
    }

    #[test]
    fn collection_with_numbered_reports_is_found_by_id() {
        let collection = mojom::HidCollectionInfo {
            input_reports: vec![report(3)],
            ..Default::default()
        };
        let device = mojom::HidDeviceInfo {
            has_report_id: true,
            collections: vec![collection],
            ..Default::default()
        };
        assert!(find_collection_with_report(&device, 3, HidReportType::Input).is_some());
        assert!(find_collection_with_report(&device, 0, HidReportType::Input).is_none());
        assert!(find_collection_with_report(&device, 4, HidReportType::Input).is_none());
    }

    #[test]
    fn unprotected_reports_are_detected() {
        let collection = mojom::HidCollectionInfo {
            usage: usage(mojom::kGenericDesktopMouse, mojom::kPageGenericDesktop),
            feature_reports: vec![report(0)],
            ..Default::default()
        };
        assert!(collection_has_unprotected_reports(&collection));
    }

    #[test]
    fn usage_page_search_looks_into_application_children() {
        let child = mojom::HidCollectionInfo {
            collection_type: mojom::kHIDCollectionTypeApplication,
            usage: usage(0x01, 0x0C),
            output_reports: vec![report(1)],
            ..Default::default()
        };
        // The C++ code returns false when the top collection has no such report,
        // so the parent holds the report too.
        let parent = mojom::HidCollectionInfo {
            collection_type: 0,
            output_reports: vec![report(1)],
            children: vec![child],
            ..Default::default()
        };
        assert!(has_report_in_collection_with_usage_page(
            &parent,
            1,
            HidReportType::Output,
            0x0C,
        ));
        assert!(!has_report_in_collection_with_usage_page(
            &parent,
            0,
            HidReportType::Output,
            0x0C,
        ));
    }
}
