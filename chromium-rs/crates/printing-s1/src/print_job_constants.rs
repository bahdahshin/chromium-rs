// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/print_job_constants.h` and `printing/print_job_constants.cc`.
//!
//! The `kSetting...` strings are the keys of the print settings dictionary,
//! and are kept exactly as in C++. The Chromium OS keys are included.

pub const K_IS_FIRST_REQUEST: &str = "isFirstRequest";
pub const K_PREVIEW_REQUEST_ID: &str = "requestID";
pub const K_PREVIEW_UIID: &str = "previewUIID";
pub const K_SETTING_BORDERLESS: &str = "borderless";
pub const K_SETTING_CAPABILITIES: &str = "capabilities";
pub const K_SETTING_COLLATE: &str = "collate";
pub const K_SETTING_COLOR: &str = "color";
pub const K_SETTING_SET_COLOR_AS_DEFAULT: &str = "setColorAsDefault";
pub const K_SETTING_CONTENT_HEIGHT: &str = "contentHeight";
pub const K_SETTING_CONTENT_WIDTH: &str = "contentWidth";
pub const K_SETTING_COPIES: &str = "copies";
pub const K_SETTING_DEVICE_NAME: &str = "deviceName";
pub const K_SETTING_DISABLE_SCALING: &str = "disableScaling";
pub const K_SETTING_DPI_DEFAULT: &str = "dpiDefault";
pub const K_SETTING_DPI_HORIZONTAL: &str = "dpiHorizontal";
pub const K_SETTING_DPI_VERTICAL: &str = "dpiVertical";
pub const K_SETTING_DUPLEX_MODE: &str = "duplex";
pub const K_SETTING_HEADER_FOOTER_ENABLED: &str = "headerFooterEnabled";
pub const K_SETTING_HEADER_FOOTER_INTERSTICE: f32 = 14.2;
pub const K_SETTING_HEADER_FOOTER_DATE: &str = "date";
pub const K_SETTING_HEADER_FOOTER_TITLE: &str = "title";
pub const K_SETTING_HEADER_FOOTER_URL: &str = "url";
pub const K_SETTING_LANDSCAPE: &str = "landscape";
pub const K_SETTING_MEDIA_SIZE: &str = "mediaSize";
pub const K_SETTING_MEDIA_SIZE_HEIGHT_MICRONS: &str = "height_microns";
pub const K_SETTING_MEDIA_SIZE_WIDTH_MICRONS: &str = "width_microns";
pub const K_SETTINGS_IMAGEABLE_AREA_LEFT_MICRONS: &str = "imageable_area_left_microns";
pub const K_SETTINGS_IMAGEABLE_AREA_BOTTOM_MICRONS: &str = "imageable_area_bottom_microns";
pub const K_SETTINGS_IMAGEABLE_AREA_RIGHT_MICRONS: &str = "imageable_area_right_microns";
pub const K_SETTINGS_IMAGEABLE_AREA_TOP_MICRONS: &str = "imageable_area_top_microns";
pub const K_SETTING_MEDIA_SIZE_VENDOR_ID: &str = "vendor_id";
pub const K_SETTING_MEDIA_SIZE_IS_DEFAULT: &str = "is_default";
pub const K_SETTING_MEDIA_TYPE: &str = "mediaType";
pub const K_SETTING_MARGIN_BOTTOM: &str = "marginBottom";
pub const K_SETTING_MARGIN_LEFT: &str = "marginLeft";
pub const K_SETTING_MARGIN_RIGHT: &str = "marginRight";
pub const K_SETTING_MARGIN_TOP: &str = "marginTop";
pub const K_SETTING_MARGINS_CUSTOM: &str = "marginsCustom";
pub const K_SETTING_MARGINS_TYPE: &str = "marginsType";
pub const K_SETTING_PREVIEW_PAGE_COUNT: &str = "pageCount";
pub const K_SETTING_PAGE_RANGE: &str = "pageRange";
pub const K_SETTING_PAGE_RANGE_FROM: &str = "from";
pub const K_SETTING_PAGE_RANGE_TO: &str = "to";
pub const K_SETTING_PAGE_WIDTH: &str = "pageWidth";
pub const K_SETTING_PAGE_HEIGHT: &str = "pageHeight";
pub const K_SETTING_PIN_VALUE: &str = "pinValue";
pub const K_SETTING_POLICIES: &str = "policies";
pub const K_SETTING_PREVIEW_MODIFIABLE: &str = "previewModifiable";
pub const K_SETTING_PRINTABLE_AREA_X: &str = "printableAreaX";
pub const K_SETTING_PRINTABLE_AREA_Y: &str = "printableAreaY";
pub const K_SETTING_PRINTABLE_AREA_WIDTH: &str = "printableAreaWidth";
pub const K_SETTING_PRINTABLE_AREA_HEIGHT: &str = "printableAreaHeight";
pub const K_SETTING_PRINTER_DESCRIPTION: &str = "printerDescription";
pub const K_SETTING_PRINTER_NAME: &str = "printerName";
pub const K_SETTING_PRINTER_OPTIONS: &str = "printerOptions";
pub const K_SETTING_PRINTER_TYPE: &str = "printerType";
pub const K_SETTING_PRINT_TO_GOOGLE_DRIVE: &str = "printToGoogleDrive";
pub const K_SETTING_SCALE_FACTOR: &str = "scaleFactor";
pub const K_SETTING_SCALING_TYPE: &str = "scalingType";
pub const K_SETTING_PAGES_PER_SHEET: &str = "pagesPerSheet";
pub const K_SETTING_RASTERIZE_PDF: &str = "rasterizePDF";
pub const K_SETTING_RASTERIZE_PDF_DPI: &str = "rasterizePdfDpi";
pub const K_SETTING_TICKET: &str = "ticket";
pub const K_SETTING_SEND_USER_INFO: &str = "sendUserInfo";
pub const K_SETTING_SHOULD_PRINT_BACKGROUNDS: &str = "shouldPrintBackgrounds";
pub const K_SETTING_SHOULD_PRINT_SELECTION_ONLY: &str = "shouldPrintSelectionOnly";
pub const K_SETTING_SHOW_SYSTEM_DIALOG: &str = "showSystemDialog";
pub const K_SETTING_USERNAME: &str = "username";
pub const K_SETTING_ADVANCED_SETTINGS: &str = "advancedSettings";
pub const FIRST_PAGE_INDEX: i32 = 0;
pub const COMPLETE_PREVIEW_DOCUMENT_INDEX: i32 = -1;
pub const K_SETTING_OPEN_PDF_IN_PREVIEW: &str = "openPDFInPreview";
pub const K_INVALID_PAGE_INDEX: u32 = i32::MAX as u32;
pub const K_MAX_PAGE_COUNT: u32 = i32::MAX as u32;
pub const K_SETTING_IPP_CLIENT_INFO: &str = "ipp-client-info";
pub const K_SETTING_IPP_CLIENT_NAME: &str = "ipp-client-name";
pub const K_SETTING_IPP_CLIENT_PATCHES: &str = "ipp-client-patches";
pub const K_SETTING_IPP_CLIENT_STRING_VERSION: &str = "ipp-client-string-version";
pub const K_SETTING_IPP_CLIENT_TYPE: &str = "ipp-client-type";
pub const K_SETTING_IPP_CLIENT_VERSION: &str = "ipp-client-version";
pub const K_SETTING_PREVIEW_IS_FROM_ARC: &str = "previewIsFromArc";
pub const K_SETTING_PRINTER_MANUALLY_SELECTED: &str = "printerManuallySelected";
pub const K_SETTING_PRINTER_STATUS_REASON: &str = "printerStatusReason";

/// `HorizontalHeaderFooterPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizontalHeaderFooterPosition {
    Left,
    Center,
    Right,
}

/// `VerticalHeaderFooterPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalHeaderFooterPosition {
    Top,
    Bottom,
}

/// `ScalingType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalingType {
    Default,
    FitToPage,
    FitToPaper,
    ActualSize,
    Custom,
}

/// `SCALING_TYPE_LAST`.
pub const SCALING_TYPE_LAST: ScalingType = ScalingType::Custom;
