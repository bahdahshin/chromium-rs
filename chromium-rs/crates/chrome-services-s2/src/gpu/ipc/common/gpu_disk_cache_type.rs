// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `gpu/ipc/common/gpu_disk_cache_type.h` that
//! `decoder_client.h` needs. The handle types, `GetGpuDiskCacheSubdir` and the
//! stream output are not ported.

/// `gpu::GpuDiskCacheType`: the kinds of blob that the GPU process caches on
/// disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GpuDiskCacheType {
    /// `kGlShaders`.
    GlShaders,
    /// `kDawnWebGPU`.
    DawnWebGpu,
    /// `kDawnGraphite`.
    DawnGraphite,
}
