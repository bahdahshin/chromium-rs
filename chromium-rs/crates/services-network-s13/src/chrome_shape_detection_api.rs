// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/shape_detection/chrome_shape_detection_api.h`.
//!
//! The C header is a C ABI: a struct of function pointers, and the results
//! come back through out parameters. The functions are a trait here, and the
//! results are return values. The C struct of pointers is not ported, since a
//! Rust trait object plays its role.

/// `ChromeBarcodeFormat`: a bit set of the formats below.
pub type ChromeBarcodeFormat = u32;

/// `CHROME_BARCODE_FORMAT_UNKNOWN`.
pub const CHROME_BARCODE_FORMAT_UNKNOWN: ChromeBarcodeFormat = 0;
/// `CHROME_BARCODE_FORMAT_AZTEC`.
pub const CHROME_BARCODE_FORMAT_AZTEC: ChromeBarcodeFormat = 1 << 0;
/// `CHROME_BARCODE_FORMAT_CODE_128`.
pub const CHROME_BARCODE_FORMAT_CODE_128: ChromeBarcodeFormat = 1 << 1;
/// `CHROME_BARCODE_FORMAT_CODE_39`.
pub const CHROME_BARCODE_FORMAT_CODE_39: ChromeBarcodeFormat = 1 << 2;
/// `CHROME_BARCODE_FORMAT_CODE_93`.
pub const CHROME_BARCODE_FORMAT_CODE_93: ChromeBarcodeFormat = 1 << 3;
/// `CHROME_BARCODE_FORMAT_CODABAR`.
pub const CHROME_BARCODE_FORMAT_CODABAR: ChromeBarcodeFormat = 1 << 4;
/// `CHROME_BARCODE_FORMAT_DATA_MATRIX`.
pub const CHROME_BARCODE_FORMAT_DATA_MATRIX: ChromeBarcodeFormat = 1 << 5;
/// `CHROME_BARCODE_FORMAT_EAN_13`.
pub const CHROME_BARCODE_FORMAT_EAN_13: ChromeBarcodeFormat = 1 << 6;
/// `CHROME_BARCODE_FORMAT_EAN_8`.
pub const CHROME_BARCODE_FORMAT_EAN_8: ChromeBarcodeFormat = 1 << 7;
/// `CHROME_BARCODE_FORMAT_ITF`.
pub const CHROME_BARCODE_FORMAT_ITF: ChromeBarcodeFormat = 1 << 8;
/// `CHROME_BARCODE_FORMAT_PDF417`.
pub const CHROME_BARCODE_FORMAT_PDF417: ChromeBarcodeFormat = 1 << 9;
/// `CHROME_BARCODE_FORMAT_QR_CODE`.
pub const CHROME_BARCODE_FORMAT_QR_CODE: ChromeBarcodeFormat = 1 << 10;
/// `CHROME_BARCODE_FORMAT_UPC_A`.
pub const CHROME_BARCODE_FORMAT_UPC_A: ChromeBarcodeFormat = 1 << 11;
/// `CHROME_BARCODE_FORMAT_UPC_E`.
pub const CHROME_BARCODE_FORMAT_UPC_E: ChromeBarcodeFormat = 1 << 12;

/// `ChromePointF`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChromePointF {
    pub x: f32,
    pub y: f32,
}

/// `ChromeBarcodeDetectionResult`. The C struct has a pointer and a size for
/// the value and for the corner points: the vectors carry both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChromeBarcodeDetectionResult {
    pub value: Vec<u8>,
    pub corner_points: Vec<ChromePointF>,
    pub format: ChromeBarcodeFormat,
}

/// `ChromeShapeDetectionAPI`: the functions of the library. The C typedef
/// `ChromeShapeDetectionAPIGetter`, the exported `GetChromeShapeDetectionAPI`
/// symbol, is the lookup of [`crate::shape_detection_library_holder::NativeLibrary`].
pub trait ChromeShapeDetectionAPI {
    /// `DetectBarcodes`. `data` is the grayscale image of `width` by `height`.
    fn detect_barcodes(
        &self,
        width: usize,
        height: usize,
        data: &mut [u8],
        expected_formats: ChromeBarcodeFormat,
    ) -> Vec<ChromeBarcodeDetectionResult>;

    /// `DestroyDetectionResults`: the results of a detection are given back.
    fn destroy_detection_results(&self, results: Vec<ChromeBarcodeDetectionResult>);

    /// `DetectBarcodesWithFallback`.
    fn detect_barcodes_with_fallback(
        &self,
        width: usize,
        height: usize,
        data: &mut [u8],
        expected_formats: ChromeBarcodeFormat,
        enable_noop_fallback_in_refine_transform_failure: bool,
    ) -> Vec<ChromeBarcodeDetectionResult>;
}
