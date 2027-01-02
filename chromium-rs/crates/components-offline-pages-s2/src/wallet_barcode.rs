// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/data_models/wallet_barcode.h`. The header
//! has no `.cc` file, so the whole header is ported.

/// `WalletBarcodeFormat`. The order is the order of the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    Unknown,
    UpcA,
    UpcE,
}

/// `WalletBarcodeSourceElement`: the element that the barcode was detected in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WalletBarcodeSourceElement {
    #[default]
    Img,
    Canvas,
}

/// `WalletBarcode`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WalletBarcode {
    /// The raw value of the barcode. C++ `std::string`, which may hold any
    /// bytes, so it is kept as bytes.
    pub raw_value: Vec<u8>,
    pub format: WalletBarcodeFormat,
    pub source_element: WalletBarcodeSourceElement,
}
