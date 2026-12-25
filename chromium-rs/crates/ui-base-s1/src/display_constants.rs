// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/types/display_constants.{h,cc}`: constants and enums that
//! describe displays.
//!
//! `gfx::Size` has no `const` constructor, so the sizes of the C++ constants are
//! `(width, height)` pairs here. [`size_of`] makes a `Size` from one.

use std::collections::BTreeSet;

use ui_gfx_s1::geometry::size::Size;

/// `display::kInchInMm`.
pub const INCH_IN_MM: f32 = 25.4;

/// `display::kMinLandscapeDisplaySize`, as `(width, height)`.
pub const MIN_LANDSCAPE_DISPLAY_SIZE: (i32, i32) = (320, 200);
/// `display::kMinPortraitDisplaySize`, as `(width, height)`.
pub const MIN_PORTRAIT_DISPLAY_SIZE: (i32, i32) = (200, 320);

/// A `gfx::Size` from `(width, height)`, for the sizes in this file.
pub fn size_of(dimensions: (i32, i32)) -> Size {
    Size::new(dimensions.0, dimensions.1)
}

/// `display::GetMinimumDisplaySize`: the smallest size for a display of `size`,
/// in landscape or portrait orientation.
pub fn get_minimum_display_size(size: Size) -> Size {
    if size.width() >= size.height() {
        size_of(MIN_LANDSCAPE_DISPLAY_SIZE)
    } else {
        size_of(MIN_PORTRAIT_DISPLAY_SIZE)
    }
}

/// `display::kInvalidDisplayId`: a display ID that is not valid.
pub const INVALID_DISPLAY_ID: i64 = -1;

/// `display::kEdidBasedDisplayIdFlag`: set in EDID-based display IDs.
pub const EDID_BASED_DISPLAY_ID_FLAG: i64 = 1 << 62;

/// `display::kDefaultDisplayId`: a valid display ID for when no display is
/// connected.
pub const DEFAULT_DISPLAY_ID: i64 = -2;

/// `display::kUnifiedDisplayId`: the virtual display of a unified desktop.
pub const UNIFIED_DISPLAY_ID: i64 = -10;

/// `display::kInvalidYearOfManufacture`.
pub const INVALID_YEAR_OF_MANUFACTURE: i32 = -1;

/// `display::kDeviceScaleFactorErrorTolerance`: the scale factors within this
/// distance are the same.
pub const DEVICE_SCALE_FACTOR_ERROR_TOLERANCE: f32 = 0.01;

/// `display::kMinHDRCapableMaxLuminanceRelative`.
pub const MIN_HDR_CAPABLE_MAX_LUMINANCE_RELATIVE: f32 = 1.0625;

/// `display::kSDRJoint`: SDR content is shown at this share of the brightness.
pub const SDR_JOINT: f32 = 0.75;

/// `display::kHDRLevel`: the HDR level multiplier.
pub const HDR_LEVEL: f32 = 4.0;

/// `display::MultipleDisplayState`: the state of a multi-display configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MultipleDisplayState {
    #[default]
    Invalid = 0,
    Headless = 1,
    Single = 2,
    /// Two or more displays in mirror mode.
    MultiMirror = 3,
    /// Two or more displays in extended mode.
    MultiExtended = 4,
}

/// `display::DisplayConnectionType`: the kind of video output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DisplayConnectionType {
    #[default]
    None = 0,
    Unknown = 1 << 0,
    Internal = 1 << 1,
    Vga = 1 << 2,
    Hdmi = 1 << 3,
    Dvi = 1 << 4,
    DisplayPort = 1 << 5,
    Network = 1 << 6,
}

/// `display::DisplayConnectionTypeString`: the name of the output, as the
/// metrics and logs use it.
pub fn display_connection_type_string(connection_type: DisplayConnectionType) -> String {
    match connection_type {
        DisplayConnectionType::None => "none",
        DisplayConnectionType::Unknown => "unknown",
        DisplayConnectionType::Internal => "internal",
        DisplayConnectionType::Vga => "vga",
        DisplayConnectionType::Hdmi => "hdmi",
        DisplayConnectionType::Dvi => "dvi",
        DisplayConnectionType::DisplayPort => "dp",
        DisplayConnectionType::Network => "network",
    }
    .to_owned()
}

/// `display::ContentProtectionMethod`: the protection that a video output uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContentProtectionMethod {
    #[default]
    None = 0,
    /// HDCP type 0, which is the default. C++ `CONTENT_PROTECTION_METHOD_HDCP`.
    HdcpType0 = 1 << 0,
    HdcpType1 = 1 << 1,
}

impl ContentProtectionMethod {
    /// `CONTENT_PROTECTION_METHOD_HDCP`, the same as `HdcpType0`.
    pub const HDCP: Self = Self::HdcpType0;
}

/// `display::kContentProtectionMethodHdcpAll`: all the HDCP types.
pub const CONTENT_PROTECTION_METHOD_HDCP_ALL: u32 =
    ContentProtectionMethod::HdcpType0 as u32 | ContentProtectionMethod::HdcpType1 as u32;

/// `display::HDCPState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HdcpState {
    #[default]
    Undesired = 0,
    Desired = 1,
    Enabled = 2,
}

/// `display::PanelOrientation`: the orientation of the panel, against its
/// natural orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PanelOrientation {
    #[default]
    Normal = 0,
    BottomUp = 1,
    LeftUp = 2,
    RightUp = 3,
}

/// `display::PrivacyScreenState`: whether an ePrivacy screen exists, and its
/// state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrivacyScreenState {
    #[default]
    Disabled = 0,
    Enabled = 1,
    /// Forced off by an external switch. Setting it to enabled fails.
    DisabledLocked = 2,
    /// Forced on by an external switch. Setting it to disabled fails.
    EnabledLocked = 3,
    NotSupported = 4,
}

impl PrivacyScreenState {
    /// `kPrivacyScreenLegacyStateLast`.
    pub const LEGACY_STATE_LAST: Self = Self::DisabledLocked;
    /// `kPrivacyScreenStateLast`.
    pub const STATE_LAST: Self = Self::NotSupported;
}

/// `display::ConfigurationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigurationType {
    /// A full configuration. It may blank the screen to reach the target.
    #[default]
    Full,
    /// A seamless configuration. It fails when it would show artifacts.
    Seamless,
}

/// `display::ModesetFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModesetFlag {
    /// Test the configuration without applying it.
    TestModeset,
    /// Apply the configuration.
    CommitModeset,
    /// The test or commit fails unless it is seamless.
    SeamlessModeset,
}

/// `display::ModesetFlags`, an `base::EnumSet` in C++.
pub type ModesetFlags = BTreeSet<ModesetFlag>;

/// `display::VariableRefreshRateState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VariableRefreshRateState {
    #[default]
    Disabled = 0,
    Enabled = 1,
    NotCapable = 2,
}

/// `display::kDsf_1_333`: the float closest to the scale factor 4/3.
/// The shortest decimal that is the same float as `1.33333337306976318359375`.
pub const DSF_1_333: f32 = 1.333_333_4;
/// `display::kDsf_1_777`: the float closest to the scale factor 16/9.
pub const DSF_1_777: f32 = 1.777_777_9;
/// `display::kDsf_2_252`: the float closest to 2.252252...
pub const DSF_2_252: f32 = 2.252_252_3;
/// `display::kDsf_2_666`: the float closest to 8/3.
pub const DSF_2_666: f32 = 2.666_666_7;
/// `display::kDsf_1_8`: the float closest to 1.8.
pub const DSF_1_8: f32 = 1.800_000_1;

/// `display::kDsfStr_1_333`: the exact decimal value of [`DSF_1_333`].
pub const DSF_STR_1_333: &str = "1.33333337306976318359375";
/// `display::kDsfStr_1_777`.
pub const DSF_STR_1_777: &str = "1.77777779102325439453125";
/// `display::kDsfStr_2_252`.
pub const DSF_STR_2_252: &str = "2.2522523403167724609375";
/// `display::kDsfStr_2_666`.
pub const DSF_STR_2_666: &str = "2.6666667461395263671875";
/// `display::kDsfStr_1_8`.
pub const DSF_STR_1_8: &str = "1.80000007152557373046875";

/// `display::kNumOfZoomFactors`: the number of zoom factors in a list.
pub const NUM_OF_ZOOM_FACTORS: usize = 9;

/// `display::ZoomListBucket`: a minimum display width, and the zoom list for it.
pub type ZoomListBucket = (i32, [f32; NUM_OF_ZOOM_FACTORS]);

/// `display::ZoomListBucketDsf`: a minimum device scale factor, and its zoom
/// list.
pub type ZoomListBucketDsf = (f32, [f32; NUM_OF_ZOOM_FACTORS]);

/// `display::kZoomListBuckets`: zoom lists for displays of unit scale factor.
/// A display uses the last bucket whose width is below its own width.
pub const ZOOM_LIST_BUCKETS: [ZoomListBucket; 8] = [
    (0, [0.60, 0.65, 0.70, 0.75, 0.80, 0.85, 0.90, 0.95, 1.0]),
    (720, [0.70, 0.75, 0.80, 0.85, 0.90, 0.95, 1.0, 1.05, 1.10]),
    (800, [0.75, 0.80, 0.85, 0.90, 0.95, 1.0, 1.05, 1.10, 1.15]),
    (960, [0.90, 0.95, 1.0, 1.05, 1.10, 1.15, 1.20, 1.25, 1.30]),
    (1280, [0.90, 1.0, 1.05, 1.10, 1.15, 1.20, 1.25, 1.30, 1.50]),
    (1920, [1.0, 1.10, 1.15, 1.20, 1.30, 1.40, 1.50, 1.75, 2.00]),
    (3840, [1.0, 1.10, 1.20, 1.40, 1.60, 1.80, 2.00, 2.20, 2.40]),
    (5120, [1.0, 1.25, 1.50, 1.75, 2.00, 2.25, 2.50, 2.75, 3.00]),
];

/// `display::kZoomListBucketsForDsf`: zoom lists for the default device scale
/// factors. They include the zoom that gives the native resolution. The list of
/// factors must match the defaults in `display_change_observer.cc`.
pub const ZOOM_LIST_BUCKETS_FOR_DSF: [ZoomListBucketDsf; 10] = [
    (1.2, [0.7, 0.8, 1.0 / 1.2, 0.9, 0.95, 1.0, 1.1, 1.2, 1.3]),
    (1.25, [0.7, 1.0 / 1.25, 0.85, 0.9, 0.95, 1.0, 1.1, 1.2, 1.3]),
    (
        DSF_1_333,
        [0.7, 1.0 / DSF_1_333, 0.85, 0.9, 0.95, 1.0, 1.1, 1.2, 1.3],
    ),
    (1.6, [1.0 / 1.6, 0.7, 0.75, 0.8, 0.85, 0.9, 1.0, 1.15, 1.3]),
    (
        DSF_1_777,
        [1.0 / DSF_1_777, 0.65, 0.75, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3],
    ),
    (
        DSF_1_8,
        [1.0 / DSF_1_8, 0.65, 0.75, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3],
    ),
    (2.0, [1.0 / 2.0, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5]),
    (
        DSF_2_252,
        [1.0 / DSF_2_252, 0.6, 0.7, 0.8, 0.9, 1.0, 1.15, 1.3, 1.5],
    ),
    (2.4, [1.0 / 2.4, 0.5, 0.6, 0.8, 0.9, 1.0, 1.2, 1.35, 1.5]),
    (
        DSF_2_666,
        [1.0 / DSF_2_666, 0.5, 0.6, 0.8, 0.9, 1.0, 1.2, 1.35, 1.5],
    ),
];

/// The known display sizes, as `(width, height)`. The C++ names are kept in the
/// comments.
pub const WXGA_768: (i32, i32) = (1366, 768); // kWXGA_768
/// `kWXGA_800`.
pub const WXGA_800: (i32, i32) = (1280, 800);
/// `kHD_PLUS`.
pub const HD_PLUS: (i32, i32) = (1600, 900);
/// `kFHD`.
pub const FHD: (i32, i32) = (1920, 1080);
/// `kSHD`.
pub const SHD: (i32, i32) = (1280, 720);
/// `kWUXGA`.
pub const WUXGA: (i32, i32) = (1920, 1200);
/// `kFHD_1280`.
pub const FHD_1280: (i32, i32) = (1920, 1280);
/// `k2K`.
pub const K2: (i32, i32) = (2256, 1504);
/// `k4K_UHD`.
pub const K4K_UHD: (i32, i32) = (3840, 2160);
/// `k4K_WUHD`.
pub const K4K_WUHD: (i32, i32) = (5120, 2160);
/// `k8k_UHD`.
pub const K8K_UHD: (i32, i32) = (7680, 4320);
/// `kQHD`.
pub const QHD: (i32, i32) = (2560, 1440);
/// `kWQXGA`.
pub const WQXGA: (i32, i32) = (2560, 1600);
/// `kQXGA_P` (Dru).
pub const QXGA_P: (i32, i32) = (1536, 2048);
/// `kQHD_PLUS` (Chell).
pub const QHD_PLUS: (i32, i32) = (3200, 1800);
/// `kLux` (a Chromebook panel).
pub const LUX: (i32, i32) = (2160, 1440);
/// `kLink` (a Chromebook panel).
pub const LINK: (i32, i32) = (2560, 1700);
/// `kEveDisplay` (a Chromebook panel).
pub const EVE_DISPLAY: (i32, i32) = (2400, 1600);
/// `kNocturne` (a Chromebook panel).
pub const NOCTURNE: (i32, i32) = (3000, 2000);

/// `display::SizeErrorCheckType`: how the size of a screenshot is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeErrorCheckType {
    /// An exact match.
    Exact,
    /// A match within an epsilon.
    Epsilon,
    /// Do not check the error.
    Skip,
}

/// `display::DisplayData`: one known panel, and what the display should show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayData {
    /// The diagonal size, in inches.
    pub diagonal_size: f32,
    /// The resolution, as `(width, height)`.
    pub resolution: (i32, i32),
    /// The expected device scale factor.
    pub expected_dsf: f32,
    /// The expected size in DIP, as `(width, height)`.
    pub expected_dp_size: (i32, i32),
    /// True if the panel is outside the range that is supported.
    pub bad_range: bool,
    /// How the size of a screenshot is checked.
    pub screenshot_size_error: SizeErrorCheckType,
}

use SizeErrorCheckType::{Epsilon, Exact};

/// `display::lcd_display_configs`: the known LCD panels. Keep it in line with
/// the list used for the ui.DisplayValidation tast test.
pub const LCD_DISPLAY_CONFIGS: &[DisplayData] = &[
    DisplayData {
        diagonal_size: 9.7,
        resolution: QXGA_P,
        expected_dsf: 2.0,
        expected_dp_size: (768, 1024),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 10.0,
        resolution: WXGA_800,
        expected_dsf: 1.25,
        expected_dp_size: (1024, 640),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 10.1,
        resolution: WXGA_800,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_800,
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 10.1,
        resolution: FHD,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 675),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 10.1,
        resolution: WUXGA,
        expected_dsf: DSF_1_777,
        expected_dp_size: (1080, 675),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 10.5,
        resolution: WUXGA,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 750),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 11.6,
        resolution: WXGA_768,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_768,
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 11.6,
        resolution: SHD,
        expected_dsf: 1.0,
        expected_dp_size: SHD,
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 11.6,
        resolution: FHD,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 675),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.0,
        resolution: FHD,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 675),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.1,
        resolution: WXGA_800,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_800,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.2,
        resolution: WUXGA,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 750),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.2,
        resolution: FHD,
        expected_dsf: 1.6,
        expected_dp_size: (1200, 675),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.3,
        resolution: QHD,
        expected_dsf: 2.0,
        expected_dp_size: (1280, 720),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.0,
        resolution: FHD,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 864),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.1,
        resolution: K4K_UHD,
        expected_dsf: DSF_2_666,
        expected_dp_size: (1440, 810),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.3,
        resolution: WXGA_768,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_768,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.3,
        resolution: FHD,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 864),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.3,
        resolution: K2,
        expected_dsf: 1.6,
        expected_dp_size: (1410, 940),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.3,
        resolution: K4K_UHD,
        expected_dsf: DSF_2_666,
        expected_dp_size: (1440, 810),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.5,
        resolution: FHD,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 864),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.5,
        resolution: FHD_1280,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 1024),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.5,
        resolution: K2,
        expected_dsf: 1.6,
        expected_dp_size: (1410, 940),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 13.6,
        resolution: K2,
        expected_dsf: 1.6,
        expected_dp_size: (1410, 940),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: WXGA_768,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_768,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: FHD,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 864),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: WUXGA,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 960),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: WQXGA,
        expected_dsf: 1.6,
        expected_dp_size: (1600, 1000),
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: K4K_UHD,
        expected_dsf: DSF_2_666,
        expected_dp_size: (1440, 810),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 15.6,
        resolution: WXGA_768,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_768,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 15.6,
        resolution: WUXGA,
        expected_dsf: 1.0,
        expected_dp_size: WUXGA,
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 15.6,
        resolution: FHD,
        expected_dsf: 1.0,
        expected_dp_size: FHD,
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 15.6,
        resolution: K4K_UHD,
        expected_dsf: 2.4,
        expected_dp_size: (1600, 900),
        bad_range: false,
        screenshot_size_error: Epsilon,
    },
    DisplayData {
        diagonal_size: 17.0,
        resolution: HD_PLUS,
        expected_dsf: 1.0,
        expected_dp_size: HD_PLUS,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 17.0,
        resolution: FHD,
        expected_dsf: 1.0,
        expected_dp_size: (1920, 1080),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 17.3,
        resolution: FHD,
        expected_dsf: 1.0,
        expected_dp_size: (1920, 1080),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 18.51,
        resolution: WXGA_768,
        expected_dsf: 1.0,
        expected_dp_size: WXGA_768,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    // Non-standard panels.
    DisplayData {
        diagonal_size: 11.0,
        resolution: LUX,
        expected_dsf: DSF_1_8,
        expected_dp_size: (1200, 800),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.0,
        resolution: (1366, 912),
        expected_dsf: 1.0,
        expected_dp_size: (1366, 912),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.3,
        resolution: EVE_DISPLAY,
        expected_dsf: 2.0,
        expected_dp_size: (1200, 800),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.85,
        resolution: LINK,
        expected_dsf: 2.0,
        expected_dp_size: (1280, 850),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 12.3,
        resolution: NOCTURNE,
        expected_dsf: DSF_2_252,
        expected_dp_size: (1332, 888),
        bad_range: false,
        screenshot_size_error: Epsilon,
    },
    DisplayData {
        diagonal_size: 13.3,
        resolution: QHD_PLUS,
        expected_dsf: 2.0,
        expected_dp_size: (1600, 900),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    // Chromebases.
    DisplayData {
        diagonal_size: 19.5,
        resolution: HD_PLUS,
        expected_dsf: 1.0,
        expected_dp_size: HD_PLUS,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 21.5,
        resolution: FHD,
        expected_dsf: 1.0,
        expected_dp_size: FHD,
        bad_range: true,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 23.8,
        resolution: FHD,
        expected_dsf: 1.0,
        expected_dp_size: FHD,
        bad_range: true,
        screenshot_size_error: Exact,
    },
];

/// `display::oled_display_configs`: the known OLED panels.
pub const OLED_DISPLAY_CONFIGS: &[DisplayData] = &[
    DisplayData {
        diagonal_size: 13.3,
        resolution: K4K_UHD,
        expected_dsf: DSF_2_666,
        expected_dp_size: (1440, 810),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 14.0,
        resolution: WUXGA,
        expected_dsf: DSF_1_333,
        expected_dp_size: (1440, 900),
        bad_range: false,
        screenshot_size_error: Exact,
    },
    DisplayData {
        diagonal_size: 15.6,
        resolution: FHD,
        expected_dsf: 1.25,
        expected_dp_size: (1536, 864),
        bad_range: false,
        screenshot_size_error: Exact,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_display_size_follows_orientation() {
        assert_eq!(
            get_minimum_display_size(Size::new(1920, 1080)),
            Size::new(320, 200)
        );
        assert_eq!(
            get_minimum_display_size(Size::new(1080, 1920)),
            Size::new(200, 320)
        );
    }

    #[test]
    fn connection_type_strings() {
        assert_eq!(
            display_connection_type_string(DisplayConnectionType::None),
            "none"
        );
        assert_eq!(
            display_connection_type_string(DisplayConnectionType::DisplayPort),
            "dp"
        );
        assert_eq!(
            display_connection_type_string(DisplayConnectionType::Network),
            "network"
        );
    }

    #[test]
    fn zoom_lists_are_in_order() {
        for bucket in ZOOM_LIST_BUCKETS.windows(2) {
            assert!(bucket[0].0 < bucket[1].0);
        }
        for bucket in ZOOM_LIST_BUCKETS_FOR_DSF.windows(2) {
            assert!(bucket[0].0 < bucket[1].0);
        }
    }

    #[test]
    fn hdcp_all_is_both_types() {
        assert_eq!(CONTENT_PROTECTION_METHOD_HDCP_ALL, 0b11);
    }
}
