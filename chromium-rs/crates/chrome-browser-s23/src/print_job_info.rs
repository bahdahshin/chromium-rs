// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `chrome/browser/ash/printing/history/print_job_info.proto`
//! (package `ash.printing.proto`), which the print job database stores. No
//! crate has the generated code, so the messages are plain structs with the
//! same fields, as the proto3 defaults give them.
//!
//! The enums keep the proto numbers as their discriminants. Each enum's
//! `#[default]` is the value 0, which is the proto3 default.

/// `MediaSize`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSize {
    pub width: i32,
    pub height: i32,
    pub vendor_id: String,
}

/// `PrintSettings::ColorMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    BlackAndWhite = 0,
    Color = 1,
}

/// `PrintSettings::DuplexMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DuplexMode {
    #[default]
    OneSided = 0,
    TwoSidedLongEdge = 1,
    TwoSidedShortEdge = 2,
}

/// `PrintSettings`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrintSettings {
    pub color: ColorMode,
    pub duplex: DuplexMode,
    pub media_size: Option<MediaSize>,
    pub copies: i32,
}

/// `Printer::PrinterSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrinterSource {
    #[default]
    User = 0,
    Policy = 1,
}

/// `Printer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    pub uri: String,
    pub source: PrinterSource,
    pub id: String,
}

/// `PrintJobInfo::PrintJobSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintJobSource {
    #[default]
    PrintPreview = 0,
    Arc = 1,
    Extension = 2,
    PrintPreviewIncognito = 3,
    IsolatedWebApp = 4,
}

/// `PrintJobInfo::PrintJobStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintJobStatus {
    #[default]
    Failed = 0,
    Canceled = 1,
    Printed = 2,
}

/// `PrintJobInfo::PrinterErrorCode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrinterErrorCode {
    #[default]
    NoError = 0,
    PaperJam = 1,
    OutOfPaper = 2,
    OutOfInk = 3,
    DoorOpen = 4,
    PrinterUnreachable = 5,
    TrayMissing = 6,
    OutputFull = 7,
    Stopped = 8,
    FilterFailed = 9,
    UnknownError = 10,
    ClientUnauthorized = 11,
    ExpiredCertificate = 12,
}

/// `PrintJobInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrintJobInfo {
    pub id: String,
    pub title: String,
    pub source: PrintJobSource,
    pub source_id: String,
    pub status: PrintJobStatus,
    pub creation_time: i64,
    pub completion_time: i64,
    pub printer: Option<Printer>,
    pub settings: Option<PrintSettings>,
    pub number_of_pages: i32,
    pub printer_error_code: PrinterErrorCode,
}
