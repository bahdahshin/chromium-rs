// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_metrics.{h,cc}`.
//!
//! The histograms are recorded in a [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;

/// Histogram for recording ambient search queries.
pub const AMBIENT_SEARCH_QUERY_HISTOGRAM_NAME: &str = "Search.Ambient.Query";
/// Histogram for recording camera open events.
pub const SEARCH_CAMERA_OPEN_HISTOGRAM_NAME: &str = "Search.Image.Camera.Open";
/// Histogram for recording camera result events.
pub const SEARCH_CAMERA_RESULT_HISTOGRAM_NAME: &str = "Search.Image.Camera.Result";
/// Histogram for recording the capture result of Lens Region Search. See
/// [`LensRegionSearchCaptureResult`] for the types of results.
pub const LENS_REGION_SEARCH_CAPTURE_RESULT_HISTOGRAM_NAME: &str =
    "Search.RegionSearch.Lens.Result";

/// `CameraOpenEntryPoint`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraOpenEntryPoint {
    Omnibox = 0,
    NewTabPage = 1,
    Widget = 2,
    TasksSurface = 3,
    Keyboard = 4,
    Spotlight = 5,
    AppIconLongPress = 6,
    PlusButton = 7,
    WebSearchBar = 8,
    TranslateOnebox = 9,
    Intents = 10,
    WebImagesSearchBar = 11,
    WhatsNewPromo = 12,
    ComposeBox = 13,
}

impl CameraOpenEntryPoint {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ComposeBox;
}

/// `CameraResult`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraResult {
    SuccessCamera = 0,
    SuccessGalleryImage = 1,
    SuccessQrCode = 2,
    Dismissed = 3,
}

impl CameraResult {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Dismissed;
}

/// `AmbientSearchEntryPoint`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientSearchEntryPoint {
    ContextMenuSearchImageWithGoogleLens = 0,
    ContextMenuSearchImageWithWeb = 1,
    ContextMenuSearchRegionWithGoogleLens = 2,
    ContextMenuSearchRegionWithWeb = 3,
    ContextMenuSearchWebFor = 4,
    Omnibox = 5,
    NewTabPage = 6,
    QuickActionSearchWidget = 7,
    Keyboard = 8,
    AppIconLongPress = 9,
    Spotlight = 10,
    PlusButton = 11,
    WebSearchBar = 12,
    CompanionRegionSearch = 13,
    TranslateOnebox = 14,
    Intents = 15,
    WebImagesSearchBar = 16,
    WhatsNewPromo = 17,
    ContextMenuSearchVideoFrameWithGoogleLens = 18,
    ContextMenuSearchVideoFrameWithWeb = 19,
    LensOverlayLocationBar = 20,
    LensOverlayOverflowMenu = 21,
    ContextMenuSearchImageWithLensOverlay = 22,
    ContextMenuSearchRegionWithLensOverlay = 23,
    ContextMenuSearchVideoFrameWithLensOverlay = 24,
    ContextMenuSearchImageWithLensOverlayAccessibilityFallback = 25,
    ContextMenuSearchRegionWithLensOverlayAccessibilityFallback = 26,
    ContextMenuSearchVideoWithLensOverlayAccessibilityFallback = 27,
    LensOverlayLocationBarAccessibilityFallback = 28,
    ComposeBox = 29,
}

impl AmbientSearchEntryPoint {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ComposeBox;
}

/// `LensRegionSearchCaptureResult`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LensRegionSearchCaptureResult {
    Success = 0,
    FailedToOpenTab = 1,
    ErrorCapturingRegion = 2,
    UserExitedCaptureEscape = 3,
    UserExitedCaptureCloseButton = 4,
    UserNavigatedFromCapture = 5,
}

impl LensRegionSearchCaptureResult {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UserNavigatedFromCapture;
}

/// `RecordAmbientSearchQuery`: records an ambient search query along with the
/// entry point that started it.
pub fn record_ambient_search_query(histograms: &Histograms, entry_point: AmbientSearchEntryPoint) {
    histograms.record(AMBIENT_SEARCH_QUERY_HISTOGRAM_NAME, entry_point as i64);
}

/// `RecordCameraOpen`: records a camera open event with its entry point.
pub fn record_camera_open(histograms: &Histograms, entry_point: CameraOpenEntryPoint) {
    histograms.record(SEARCH_CAMERA_OPEN_HISTOGRAM_NAME, entry_point as i64);
}

/// `RecordCameraResult`: records a camera result.
pub fn record_camera_result(histograms: &Histograms, result: CameraResult) {
    histograms.record(SEARCH_CAMERA_RESULT_HISTOGRAM_NAME, result as i64);
}
