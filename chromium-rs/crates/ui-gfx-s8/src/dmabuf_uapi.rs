// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/linux/dmabuf_uapi.h`: the constants and ioctl numbers of the DMA
//! buffer kernel interface.
//!
//! The C++ header takes the definitions from `<linux/dma-buf.h>` for kernels
//! from 4.11 on. Those have the same values as the fallback definitions here.
//! The ioctl numbers are made with the `_IOC` layout of the generic Linux
//! encoding, which is the layout of the x86-64 kernel headers of version 6.12.
//! Other architectures, such as powerpc, use another layout.

/// `_IOC_WRITE`.
const IOC_WRITE: u64 = 1;
/// `_IOC_READ`.
const IOC_READ: u64 = 2;

/// `_IOC(dir, type, nr, size)`, with the generic field layout.
const fn ioc(dir: u64, ty: u8, nr: u8, size: u64) -> u64 {
    (dir << 30) | (size << 16) | ((ty as u64) << 8) | (nr as u64)
}

/// `DMA_BUF_BASE`.
pub const DMA_BUF_BASE: u8 = b'b';

/// `DMA_BUF_SYNC_READ`.
pub const DMA_BUF_SYNC_READ: u64 = 1;
/// `DMA_BUF_SYNC_WRITE`.
pub const DMA_BUF_SYNC_WRITE: u64 = 2;
/// `DMA_BUF_SYNC_RW`.
pub const DMA_BUF_SYNC_RW: u64 = DMA_BUF_SYNC_READ | DMA_BUF_SYNC_WRITE;
/// `DMA_BUF_SYNC_START`.
pub const DMA_BUF_SYNC_START: u64 = 0;
/// `DMA_BUF_SYNC_END`.
pub const DMA_BUF_SYNC_END: u64 = 1 << 2;

/// `struct dma_buf_sync`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DmaBufSync {
    pub flags: u64,
}

/// `struct dma_buf_export_sync_file`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DmaBufExportSyncFile {
    pub flags: u32,
    pub fd: i32,
}

/// `struct dma_buf_import_sync_file`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DmaBufImportSyncFile {
    pub flags: u32,
    pub fd: i32,
}

/// `DMA_BUF_IOCTL_SYNC`: `_IOW(DMA_BUF_BASE, 0, struct dma_buf_sync)`.
pub const DMA_BUF_IOCTL_SYNC: u64 = ioc(
    IOC_WRITE,
    DMA_BUF_BASE,
    0,
    std::mem::size_of::<DmaBufSync>() as u64,
);

/// `DMA_BUF_IOCTL_EXPORT_SYNC_FILE`: `_IOWR(DMA_BUF_BASE, 2, struct
/// dma_buf_export_sync_file)`.
pub const DMA_BUF_IOCTL_EXPORT_SYNC_FILE: u64 = ioc(
    IOC_READ | IOC_WRITE,
    DMA_BUF_BASE,
    2,
    std::mem::size_of::<DmaBufExportSyncFile>() as u64,
);

/// `DMA_BUF_IOCTL_IMPORT_SYNC_FILE`: `_IOW(DMA_BUF_BASE, 3, struct
/// dma_buf_import_sync_file)`.
pub const DMA_BUF_IOCTL_IMPORT_SYNC_FILE: u64 = ioc(
    IOC_WRITE,
    DMA_BUF_BASE,
    3,
    std::mem::size_of::<DmaBufImportSyncFile>() as u64,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_flags() {
        assert_eq!(1, DMA_BUF_SYNC_READ);
        assert_eq!(2, DMA_BUF_SYNC_WRITE);
        assert_eq!(3, DMA_BUF_SYNC_RW);
        assert_eq!(0, DMA_BUF_SYNC_START);
        assert_eq!(4, DMA_BUF_SYNC_END);
    }

    #[test]
    fn ioctl_numbers_use_the_generic_layout() {
        assert_eq!(0x4008_6200, DMA_BUF_IOCTL_SYNC);
        assert_eq!(0xC008_6202, DMA_BUF_IOCTL_EXPORT_SYNC_FILE);
        assert_eq!(0x4008_6203, DMA_BUF_IOCTL_IMPORT_SYNC_FILE);
    }
}
