// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/data_models/wallet_barcode.h`.

/// `wallet::WalletBarcodeFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WalletBarcodeFormat {
    Aztec,
    Code128,
    Code39,
    Code93,
    Codabar,
    DataMatrix,
    Ean13,
    Ean8,
    Itf,
    Pdf417,
    QrCode,
    #[default]
    Unknown,
    UpcA,
    UpcE,
}

/// `wallet::WalletBarcodeSourceElement`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WalletBarcodeSourceElement {
    /// `<img>` elements are always extracted. This is the default.
    #[default]
    Img,
    /// `<canvas>` elements are extracted only on request.
    Canvas,
}

/// `wallet::WalletBarcode`.
///
/// `raw_value` holds the bytes of the barcode as they were read. They need not
/// be UTF-8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalletBarcode {
    pub raw_value: Vec<u8>,
    pub format: WalletBarcodeFormat,
    pub source_element: WalletBarcodeSourceElement,
}
