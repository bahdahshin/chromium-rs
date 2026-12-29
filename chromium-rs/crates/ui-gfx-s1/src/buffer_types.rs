// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! How a graphics buffer will be used.

/// How a buffer will be used. Each value says which kinds of access it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferUsage {
    GpuRead,
    Scanout,
    /// Implies CPU read and write.
    ScanoutCameraReadWrite,
    CameraAndCpuReadWrite,
    ScanoutCpuReadWrite,
    ScanoutVdaWrite,
    ProtectedScanout,
    ProtectedScanoutVdaWrite,
    GpuReadCpuReadWrite,
    ScanoutVeaCpuRead,
    ScanoutFrontRendering,
    VeaReadCameraAndCpuReadWrite,
}

/// The last value of `BufferUsage`.
pub const LAST: BufferUsage = BufferUsage::VeaReadCameraAndCpuReadWrite;
