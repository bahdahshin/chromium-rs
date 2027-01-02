// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/scanning/scanning_uma.{h,cc}`: the enums of the scanning
//! histograms and [`get_resolution_enum_value`].

/// `ScanCompleteAction`: these values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanCompleteAction {
    DoneButtonClicked = 0,
    FilesAppOpened = 1,
    MediaAppOpened = 2,
}

/// `ScanMultiPageToolbarAction`: these values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanMultiPageToolbarAction {
    RemovePage = 0,
    RescanPage = 1,
}

/// `ScanJobFailureReason`: these values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanJobFailureReason {
    UnknownScannerError = 0,
    ScannerNotFound = 1,
    UnsupportedScanToPath = 2,
    SaveToDiskFailed = 3,
    DeviceBusy = 4,
    AdfJammed = 5,
    AdfEmpty = 6,
    FlatbedOpen = 7,
    IoError = 8,
    Success = 9,
}

/// `ScanJobSettingsResolution`: these values are used in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanJobSettingsResolution {
    UnexpectedDpi = 0,
    Dpi75 = 1,
    Dpi100 = 2,
    Dpi150 = 3,
    Dpi200 = 4,
    Dpi300 = 5,
    Dpi600 = 6,
}

/// `GetResolutionEnumValue`: converts a resolution in DPI to the enum value.
/// Any other resolution is `UnexpectedDpi`.
pub fn get_resolution_enum_value(resolution: i32) -> ScanJobSettingsResolution {
    match resolution {
        75 => ScanJobSettingsResolution::Dpi75,
        100 => ScanJobSettingsResolution::Dpi100,
        150 => ScanJobSettingsResolution::Dpi150,
        200 => ScanJobSettingsResolution::Dpi200,
        300 => ScanJobSettingsResolution::Dpi300,
        600 => ScanJobSettingsResolution::Dpi600,
        _ => ScanJobSettingsResolution::UnexpectedDpi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_resolutions_map_to_their_values() {
        assert_eq!(
            ScanJobSettingsResolution::Dpi75,
            get_resolution_enum_value(75)
        );
        assert_eq!(
            ScanJobSettingsResolution::Dpi100,
            get_resolution_enum_value(100)
        );
        assert_eq!(
            ScanJobSettingsResolution::Dpi150,
            get_resolution_enum_value(150)
        );
        assert_eq!(
            ScanJobSettingsResolution::Dpi200,
            get_resolution_enum_value(200)
        );
        assert_eq!(
            ScanJobSettingsResolution::Dpi300,
            get_resolution_enum_value(300)
        );
        assert_eq!(
            ScanJobSettingsResolution::Dpi600,
            get_resolution_enum_value(600)
        );
    }

    #[test]
    fn other_resolutions_are_unexpected() {
        for resolution in [0, 1, 74, 76, 299, 601, -75] {
            assert_eq!(
                ScanJobSettingsResolution::UnexpectedDpi,
                get_resolution_enum_value(resolution)
            );
        }
    }

    #[test]
    fn enum_values_match_the_histogram_numbers() {
        assert_eq!(0, ScanCompleteAction::DoneButtonClicked as i32);
        assert_eq!(2, ScanCompleteAction::MediaAppOpened as i32);
        assert_eq!(1, ScanMultiPageToolbarAction::RescanPage as i32);
        assert_eq!(9, ScanJobFailureReason::Success as i32);
        assert_eq!(6, ScanJobSettingsResolution::Dpi600 as i32);
    }
}
