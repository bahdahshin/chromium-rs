// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::SharedImageUsage` (one bit each) and `gpu::SharedImageUsageSet`.
//! From `gpu/command_buffer/common/shared_image_usage.h` and `.cc`.

use std::fmt;
use std::ops::{BitOr, BitOrAssign};

/// `gpu::SharedImageUsage`: one usage of a SharedImage, as one bit. The value
/// is the bit mask, as in the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SharedImageUsage(u32);

impl SharedImageUsage {
    /// The bit mask of the usage.
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// Image will be read via GLES2Interface.
pub const SHARED_IMAGE_USAGE_GLES2_READ: SharedImageUsage = SharedImageUsage(1 << 0);
/// Image will be read via RasterInterface.
pub const SHARED_IMAGE_USAGE_RASTER_READ: SharedImageUsage = SharedImageUsage(1 << 1);
/// Image will be read from inside Display Compositor.
pub const SHARED_IMAGE_USAGE_DISPLAY_READ: SharedImageUsage = SharedImageUsage(1 << 2);
/// Image will be written to inside Display Compositor.
pub const SHARED_IMAGE_USAGE_DISPLAY_WRITE: SharedImageUsage = SharedImageUsage(1 << 3);
/// Image will be used as a scanout buffer (overlay).
pub const SHARED_IMAGE_USAGE_SCANOUT: SharedImageUsage = SharedImageUsage(1 << 4);
/// Image will be read by Dawn (for WebGPU).
pub const SHARED_IMAGE_USAGE_WEBGPU_READ: SharedImageUsage = SharedImageUsage(1 << 5);
/// Image may use concurrent read/write access. Used by single buffered canvas.
pub const SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE: SharedImageUsage = SharedImageUsage(1 << 6);
/// Image will be used for hardware video decode acceleration.
pub const SHARED_IMAGE_USAGE_VIDEO_DECODE: SharedImageUsage = SharedImageUsage(1 << 7);
/// Image will be used as a WebGPU swapbuffer.
pub const SHARED_IMAGE_USAGE_WEBGPU_SWAP_CHAIN_TEXTURE: SharedImageUsage = SharedImageUsage(1 << 8);
/// Image will be used for CPU writes by the client. Write usage also implies
/// read usage in general; this one is write only.
pub const SHARED_IMAGE_USAGE_CPU_WRITE_ONLY: SharedImageUsage = SharedImageUsage(1 << 11);
/// Image will be created on the high performance GPU if supported.
pub const SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU: SharedImageUsage = SharedImageUsage(1 << 13);
/// Windows only: image will be backed by a DComp surface.
pub const SHARED_IMAGE_USAGE_SCANOUT_DCOMP_SURFACE: SharedImageUsage = SharedImageUsage(1 << 14);
/// Windows only: image will be backed by a DXGI swap chain.
pub const SHARED_IMAGE_USAGE_SCANOUT_DXGI_SWAP_CHAIN: SharedImageUsage = SharedImageUsage(1 << 15);
/// Image will be used as a WebGPU storage texture.
pub const SHARED_IMAGE_USAGE_WEBGPU_STORAGE_TEXTURE: SharedImageUsage = SharedImageUsage(1 << 16);
/// Image will be written via GLES2Interface.
pub const SHARED_IMAGE_USAGE_GLES2_WRITE: SharedImageUsage = SharedImageUsage(1 << 17);
/// Image will be written via RasterInterface.
pub const SHARED_IMAGE_USAGE_RASTER_WRITE: SharedImageUsage = SharedImageUsage(1 << 18);
/// Image will be written by Dawn (for WebGPU).
pub const SHARED_IMAGE_USAGE_WEBGPU_WRITE: SharedImageUsage = SharedImageUsage(1 << 19);
/// Image will contain protected content to be scanned out.
pub const SHARED_IMAGE_USAGE_PROTECTED_VIDEO: SharedImageUsage = SharedImageUsage(1 << 20);
/// Image will be used as a WebGPU shared buffer.
pub const SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER: SharedImageUsage = SharedImageUsage(1 << 21);
/// Image will be used only by the CPU for reads and writes by the client.
pub const SHARED_IMAGE_USAGE_CPU_ONLY_READ_WRITE: SharedImageUsage = SharedImageUsage(1 << 22);
/// Image will be used as a WebNN shared tensor.
pub const SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR: SharedImageUsage = SharedImageUsage(1 << 23);
/// Image will be used by one copy raster for raster source access.
pub const SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE: SharedImageUsage = SharedImageUsage(1 << 24);
/// Image will be used for CPU reads by the client.
pub const SHARED_IMAGE_USAGE_CPU_READ: SharedImageUsage = SharedImageUsage(1 << 25);
/// Image will be read by WebNN.
pub const SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR_READ: SharedImageUsage = SharedImageUsage(1 << 26);
/// Image will be written by WebNN.
pub const SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR_WRITE: SharedImageUsage =
    SharedImageUsage(1 << 27);
/// Image will be read by a hardware video encoder.
pub const SHARED_IMAGE_USAGE_VIDEO_ENCODE_ACCELERATOR: SharedImageUsage = SharedImageUsage(1 << 28);
/// The last usage that clients may use.
pub const LAST_CLIENT_USAGE: SharedImageUsage = SHARED_IMAGE_USAGE_VIDEO_ENCODE_ACCELERATOR;
/// Image will have pixels uploaded from the CPU.
pub const SHARED_IMAGE_USAGE_CPU_UPLOAD: SharedImageUsage = SharedImageUsage(1 << 29);
/// The last usage value.
pub const LAST_SHARED_IMAGE_USAGE: SharedImageUsage = SHARED_IMAGE_USAGE_CPU_UPLOAD;

/// `kExoTextureLabelPrefix`.
pub const EXO_TEXTURE_LABEL_PREFIX: &str = "ExoTexture";
/// `kCanvasResourceRasterDebugLabel`.
pub const CANVAS_RESOURCE_RASTER_DEBUG_LABEL: &str = "CanvasResourceRaster";

/// A set of `SharedImageUsage` values, stored as one bit mask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SharedImageUsageSet {
    set_storage: u32,
}

impl SharedImageUsageSet {
    /// `SharedImageUsageSet(uint32_t mask)`: the explicit constructor from a
    /// raw mask.
    pub const fn from_mask(mask: u32) -> Self {
        Self { set_storage: mask }
    }

    /// `SharedImageUsageSet(std::initializer_list<SharedImageUsage>)`: the union
    /// of the usages.
    pub fn from_usages(usages: &[SharedImageUsage]) -> Self {
        let mut set = Self::default();
        for usage in usages {
            set.set_storage |= usage.0;
        }
        set
    }

    /// `SharedImageUsageSet::PutAll`: unions `set_b` into this set.
    pub fn put_all(&mut self, set_b: SharedImageUsageSet) {
        self.set_storage |= set_b.set_storage;
    }

    /// `SharedImageUsageSet::RemoveAll`: removes all elements of `set_b`.
    pub fn remove_all(&mut self, set_b: SharedImageUsageSet) {
        self.set_storage &= !set_b.set_storage;
    }

    /// `SharedImageUsageSet::empty`.
    pub fn empty(&self) -> bool {
        self.set_storage == 0
    }

    /// `SharedImageUsageSet::Has`. Use it for the test of single elements. For a
    /// set argument, it is true if all of its elements are in this set.
    pub fn has(&self, set_b: impl Into<SharedImageUsageSet>) -> bool {
        let set_b = set_b.into();
        (self.set_storage & set_b.set_storage) == set_b.set_storage
    }

    /// `SharedImageUsageSet::HasAll` for a set. The C++ overload for a single
    /// `SharedImageUsage` is deleted; in Rust, a single usage is passed with
    /// `.into()`, and `has` is the test for it.
    pub fn has_all(&self, set_b: SharedImageUsageSet) -> bool {
        (self.set_storage & set_b.set_storage) == set_b.set_storage
    }

    /// `SharedImageUsageSet::HasAny` for a set. The C++ overload for a single
    /// `SharedImageUsage` is deleted.
    pub fn has_any(&self, set_b: SharedImageUsageSet) -> bool {
        (self.set_storage & set_b.set_storage) != 0
    }
}

impl SharedImageUsageSet {
    /// `SharedImageUsageSet::ToString`, as a method. The text is the same as
    /// the `Display` text.
    pub fn to_debug_string(&self) -> String {
        create_label_for_shared_image_usage(*self)
    }
}

impl From<SharedImageUsage> for SharedImageUsageSet {
    /// The implicit conversion from one usage to a set.
    fn from(usage: SharedImageUsage) -> Self {
        Self {
            set_storage: usage.0,
        }
    }
}

impl From<SharedImageUsageSet> for u32 {
    /// `explicit operator uint32_t()`.
    fn from(set: SharedImageUsageSet) -> u32 {
        set.set_storage
    }
}

impl BitOr for SharedImageUsageSet {
    type Output = SharedImageUsageSet;
    /// `operator|(set, set)`.
    fn bitor(mut self, rhs: SharedImageUsageSet) -> SharedImageUsageSet {
        self.put_all(rhs);
        self
    }
}

impl BitOr<SharedImageUsage> for SharedImageUsageSet {
    type Output = SharedImageUsageSet;
    /// `operator|(set, usage)`.
    fn bitor(mut self, rhs: SharedImageUsage) -> SharedImageUsageSet {
        self.put_all(rhs.into());
        self
    }
}

impl BitOr<SharedImageUsageSet> for SharedImageUsage {
    type Output = SharedImageUsageSet;
    /// `operator|(usage, set)`. Set union is order independent.
    fn bitor(self, rhs: SharedImageUsageSet) -> SharedImageUsageSet {
        rhs | self
    }
}

impl BitOr for SharedImageUsage {
    type Output = SharedImageUsageSet;
    /// `operator|(usage, usage)`.
    fn bitor(self, rhs: SharedImageUsage) -> SharedImageUsageSet {
        SharedImageUsageSet::from(self) | rhs
    }
}

impl BitOrAssign<SharedImageUsageSet> for SharedImageUsageSet {
    /// `SharedImageUsageSet::operator|=`.
    fn bitor_assign(&mut self, mask_b: SharedImageUsageSet) {
        self.put_all(mask_b);
    }
}

impl BitOrAssign<SharedImageUsage> for SharedImageUsageSet {
    fn bitor_assign(&mut self, mask_b: SharedImageUsage) {
        self.put_all(mask_b.into());
    }
}

/// `Intersection`: the elements in both sets.
pub fn intersection(set_a: SharedImageUsageSet, set_b: SharedImageUsageSet) -> SharedImageUsageSet {
    SharedImageUsageSet::from_mask(set_a.set_storage & set_b.set_storage)
}

/// The `Display` text of a set (`SharedImageUsageSet::ToString`): the labels of the
/// usages, separated by `|`. A set with no known usage has an empty label.
impl fmt::Display for SharedImageUsageSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&create_label_for_shared_image_usage(*self))
    }
}

/// `IsValidClientUsage`: the set is not empty and has no usage above the last
/// one that clients may use.
pub fn is_valid_client_usage(usage: SharedImageUsageSet) -> bool {
    // The mask of all client usages: every bit up to `LAST_CLIENT_USAGE`.
    const CLIENT_MAX: u32 = (LAST_CLIENT_USAGE.0 << 1) - 1;
    let usage_as_int = u32::from(usage);
    0 < usage_as_int && usage_as_int <= CLIENT_MAX
}

/// `HasGLES2ReadOrWriteUsage`.
pub fn has_gles2_read_or_write_usage(usage: SharedImageUsageSet) -> bool {
    usage.has_any(SharedImageUsageSet::from_usages(&[
        SHARED_IMAGE_USAGE_GLES2_READ,
        SHARED_IMAGE_USAGE_GLES2_WRITE,
    ]))
}

/// The labels of the usages, in the order of the C++ table.
const USAGE_LABELS: &[(SharedImageUsage, &str)] = &[
    (SHARED_IMAGE_USAGE_GLES2_READ, "Gles2Read"),
    (SHARED_IMAGE_USAGE_RASTER_READ, "RasterRead"),
    (SHARED_IMAGE_USAGE_DISPLAY_READ, "DisplayRead"),
    (SHARED_IMAGE_USAGE_DISPLAY_WRITE, "DisplayWrite"),
    (SHARED_IMAGE_USAGE_SCANOUT, "Scanout"),
    (SHARED_IMAGE_USAGE_WEBGPU_READ, "WebgpuRead"),
    (
        SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE,
        "ConcurrentReadWrite",
    ),
    (SHARED_IMAGE_USAGE_VIDEO_DECODE, "VideoDecode"),
    (
        SHARED_IMAGE_USAGE_WEBGPU_SWAP_CHAIN_TEXTURE,
        "WebgpuSwapChainTexture",
    ),
    (SHARED_IMAGE_USAGE_CPU_WRITE_ONLY, "CpuWriteOnly"),
    (
        SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU,
        "HighPerformanceGpu",
    ),
    (SHARED_IMAGE_USAGE_CPU_UPLOAD, "CpuUpload"),
    (
        SHARED_IMAGE_USAGE_SCANOUT_DCOMP_SURFACE,
        "ScanoutDCompSurface",
    ),
    (
        SHARED_IMAGE_USAGE_SCANOUT_DXGI_SWAP_CHAIN,
        "ScanoutDxgiSwapChain",
    ),
    (
        SHARED_IMAGE_USAGE_WEBGPU_STORAGE_TEXTURE,
        "WebgpuStorageTexture",
    ),
    (SHARED_IMAGE_USAGE_GLES2_WRITE, "Gles2Write"),
    (SHARED_IMAGE_USAGE_RASTER_WRITE, "RasterWrite"),
    (SHARED_IMAGE_USAGE_WEBGPU_WRITE, "WebgpuWrite"),
    (SHARED_IMAGE_USAGE_PROTECTED_VIDEO, "ProtectedVideo"),
    (
        SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER,
        "WebgpuSharedBuffer",
    ),
    (SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR, "WebnnSharedTensor"),
    (SHARED_IMAGE_USAGE_CPU_ONLY_READ_WRITE, "CpuOnlyReadWrite"),
    (SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE, "RasterCopySource"),
    (SHARED_IMAGE_USAGE_CPU_READ, "CpuRead"),
    (
        SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR_READ,
        "WebnnSharedTensorRead",
    ),
    (
        SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR_WRITE,
        "WebnnSharedTensorWrite",
    ),
    (
        SHARED_IMAGE_USAGE_VIDEO_ENCODE_ACCELERATOR,
        "VideoEncodeAccelerator",
    ),
];

/// `CreateLabelForSharedImageUsage`: the labels of the usages in the set,
/// joined by `|`. An empty set has an empty label. The C++ `DCHECK` that the
/// label is not empty is not kept: a set with only unnamed bits has an empty
/// label.
pub fn create_label_for_shared_image_usage(usage: SharedImageUsageSet) -> String {
    if usage.empty() {
        return String::new();
    }
    let mut label = String::new();
    for (value, name) in USAGE_LABELS {
        if !usage.has(*value) {
            continue;
        }
        if !label.is_empty() {
            label.push('|');
        }
        label.push_str(name);
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_operations() {
        let mut set = SharedImageUsageSet::default();
        assert!(set.empty());
        set |= SHARED_IMAGE_USAGE_GLES2_READ;
        set |= SHARED_IMAGE_USAGE_SCANOUT;
        assert!(set.has(SHARED_IMAGE_USAGE_GLES2_READ));
        assert!(set.has(SHARED_IMAGE_USAGE_SCANOUT));
        assert!(!set.has(SHARED_IMAGE_USAGE_RASTER_READ));
        assert!(set.has_all(SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_GLES2_READ,
            SHARED_IMAGE_USAGE_SCANOUT
        ])));
        assert!(set.has_any(SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_RASTER_READ,
            SHARED_IMAGE_USAGE_SCANOUT
        ])));
        assert!(!set.has_all(SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_RASTER_READ,
            SHARED_IMAGE_USAGE_SCANOUT
        ])));
    }

    #[test]
    fn remove_all_and_intersection() {
        let mut set = SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_GLES2_READ,
            SHARED_IMAGE_USAGE_RASTER_READ,
        ]);
        let other = SharedImageUsageSet::from(SHARED_IMAGE_USAGE_RASTER_READ);
        assert_eq!(
            intersection(set, other),
            SharedImageUsageSet::from(SHARED_IMAGE_USAGE_RASTER_READ)
        );
        set.remove_all(other);
        assert_eq!(
            set,
            SharedImageUsageSet::from(SHARED_IMAGE_USAGE_GLES2_READ)
        );
    }

    #[test]
    fn usage_or_is_order_independent() {
        let a = SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_SCANOUT;
        let b = SHARED_IMAGE_USAGE_SCANOUT | SHARED_IMAGE_USAGE_GLES2_READ;
        assert_eq!(a, b);
        assert_eq!(u32::from(a), (1 << 0) | (1 << 4));
    }

    #[test]
    fn client_usage_validity() {
        assert!(!is_valid_client_usage(SharedImageUsageSet::default()));
        assert!(is_valid_client_usage(SHARED_IMAGE_USAGE_GLES2_READ.into()));
        assert!(is_valid_client_usage(LAST_CLIENT_USAGE.into()));
        assert!(!is_valid_client_usage(SHARED_IMAGE_USAGE_CPU_UPLOAD.into()));
        assert!(is_valid_client_usage(SharedImageUsageSet::from_mask(
            0x1FFF_FFFF
        )));
        assert!(!is_valid_client_usage(SharedImageUsageSet::from_mask(
            0x2000_0000
        )));
    }

    #[test]
    fn gles2_read_or_write() {
        assert!(has_gles2_read_or_write_usage(
            SHARED_IMAGE_USAGE_GLES2_WRITE.into()
        ));
        assert!(!has_gles2_read_or_write_usage(
            SHARED_IMAGE_USAGE_RASTER_WRITE.into()
        ));
    }

    #[test]
    fn label_joins_names_in_table_order() {
        let set = SHARED_IMAGE_USAGE_SCANOUT | SHARED_IMAGE_USAGE_GLES2_READ;
        assert_eq!(
            create_label_for_shared_image_usage(set),
            "Gles2Read|Scanout"
        );
        assert_eq!(set.to_string(), "Gles2Read|Scanout");
        assert_eq!(
            create_label_for_shared_image_usage(SharedImageUsageSet::default()),
            ""
        );
        assert_eq!(
            create_label_for_shared_image_usage(SharedImageUsageSet::from_mask(1 << 9)),
            ""
        );
    }

    #[test]
    fn label_constants() {
        assert_eq!(EXO_TEXTURE_LABEL_PREFIX, "ExoTexture");
        assert_eq!(CANVAS_RESOURCE_RASTER_DEBUG_LABEL, "CanvasResourceRaster");
    }
}

/// Ports of `shared_image_usage_unittest.cc`.
#[cfg(test)]
mod unittest {
    use super::*;

    #[test]
    fn construction_from_initializer_list() {
        let usage_set = SharedImageUsageSet::from_usages(&[
            SHARED_IMAGE_USAGE_GLES2_READ,
            SHARED_IMAGE_USAGE_GLES2_WRITE,
        ]);
        assert!(usage_set.has(SHARED_IMAGE_USAGE_GLES2_READ));
        assert!(usage_set.has(SHARED_IMAGE_USAGE_GLES2_WRITE));
    }

    #[test]
    fn functions_member_operator() {
        let mut as_usage_set = SharedImageUsageSet::from(SHARED_IMAGE_USAGE_GLES2_READ);
        as_usage_set |= SHARED_IMAGE_USAGE_SCANOUT;
        assert_eq!(
            SHARED_IMAGE_USAGE_GLES2_READ.bits() | SHARED_IMAGE_USAGE_SCANOUT.bits(),
            u32::from(as_usage_set)
        );
    }

    #[test]
    fn functions_has_single_element() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_DISPLAY_READ;
        as_usage_set |= SHARED_IMAGE_USAGE_SCANOUT;
        assert!(as_usage_set.has(SHARED_IMAGE_USAGE_SCANOUT));
        assert!(as_usage_set.has(SHARED_IMAGE_USAGE_GLES2_READ));
        assert!(!as_usage_set.has(SHARED_IMAGE_USAGE_WEBGPU_READ));
    }

    #[test]
    fn functions_has_all() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_DISPLAY_READ;
        as_usage_set |= SHARED_IMAGE_USAGE_SCANOUT;
        assert!(as_usage_set.has_all(SHARED_IMAGE_USAGE_DISPLAY_READ | SHARED_IMAGE_USAGE_SCANOUT));
        assert!(
            !as_usage_set.has_all(SHARED_IMAGE_USAGE_DISPLAY_READ | SHARED_IMAGE_USAGE_WEBGPU_READ)
        );
    }

    #[test]
    fn functions_has_any() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_DISPLAY_READ;
        as_usage_set |= SHARED_IMAGE_USAGE_SCANOUT;
        assert!(
            as_usage_set.has_any(SHARED_IMAGE_USAGE_DISPLAY_READ | SHARED_IMAGE_USAGE_WEBGPU_READ)
        );
        assert!(!as_usage_set.has(SHARED_IMAGE_USAGE_CPU_UPLOAD));
        assert!(!as_usage_set
            .has_any(SHARED_IMAGE_USAGE_CPU_UPLOAD | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY));
    }

    #[test]
    fn functions_intersect() {
        let as_usage_set = SHARED_IMAGE_USAGE_WEBGPU_WRITE
            | SHARED_IMAGE_USAGE_RASTER_WRITE
            | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU;
        let as_usage_set = intersection(
            as_usage_set,
            SHARED_IMAGE_USAGE_WEBGPU_WRITE
                | SHARED_IMAGE_USAGE_CPU_UPLOAD
                | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU,
        );
        assert_eq!(
            u32::from(as_usage_set),
            u32::from(SHARED_IMAGE_USAGE_WEBGPU_WRITE | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU)
        );
    }

    #[test]
    fn global_operator_casting() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_GLES2_READ
            | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY
            | SHARED_IMAGE_USAGE_WEBGPU_READ;
        let copy = as_usage_set;
        as_usage_set |= copy | SHARED_IMAGE_USAGE_CPU_UPLOAD;
        // The C++ test unions the set with itself and a usage in one step.
        let with_self = SHARED_IMAGE_USAGE_RASTER_WRITE | as_usage_set;
        as_usage_set |= with_self;
        assert!(as_usage_set.has_all(
            SHARED_IMAGE_USAGE_GLES2_READ
                | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY
                | SHARED_IMAGE_USAGE_WEBGPU_READ
                | SHARED_IMAGE_USAGE_CPU_UPLOAD
                | SHARED_IMAGE_USAGE_RASTER_WRITE
        ));
    }

    #[test]
    fn remove_all() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_WEBGPU_WRITE
            | SHARED_IMAGE_USAGE_RASTER_WRITE
            | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU
            | SHARED_IMAGE_USAGE_CPU_UPLOAD;
        as_usage_set.remove_all(SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_CPU_UPLOAD);
        assert!(as_usage_set
            .has_all(SHARED_IMAGE_USAGE_WEBGPU_WRITE | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU));
        assert!(
            !as_usage_set.has_any(SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_CPU_UPLOAD)
        );
    }

    #[test]
    fn remove_all_but_not_present() {
        let mut as_usage_set = SHARED_IMAGE_USAGE_WEBGPU_WRITE
            | SHARED_IMAGE_USAGE_RASTER_WRITE
            | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU
            | SHARED_IMAGE_USAGE_CPU_UPLOAD;
        // CPU_WRITE_ONLY was never added. Removing it must not flip any bit.
        as_usage_set
            .remove_all(SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY);
        assert!(as_usage_set.has_all(
            SHARED_IMAGE_USAGE_WEBGPU_WRITE
                | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU
                | SHARED_IMAGE_USAGE_CPU_UPLOAD
        ));
        assert!(!as_usage_set
            .has_any(SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY));
    }

    #[test]
    fn global_operator_set_union() {
        let usage_a = SHARED_IMAGE_USAGE_CPU_WRITE_ONLY | SHARED_IMAGE_USAGE_WEBGPU_READ;
        let usage_b = SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU | SHARED_IMAGE_USAGE_RASTER_WRITE;
        let usage_set_union = usage_a | usage_b;
        assert!(usage_set_union.has_all(
            SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU
                | SHARED_IMAGE_USAGE_RASTER_WRITE
                | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY
                | SHARED_IMAGE_USAGE_WEBGPU_READ
        ));
    }

    #[test]
    fn equality() {
        let usage_a = SHARED_IMAGE_USAGE_CPU_WRITE_ONLY | SHARED_IMAGE_USAGE_WEBGPU_READ;
        let usage_b = SHARED_IMAGE_USAGE_WEBGPU_READ | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY;
        let usage_c = SharedImageUsageSet::from(SHARED_IMAGE_USAGE_CPU_WRITE_ONLY);
        let usage_d = SHARED_IMAGE_USAGE_CPU_WRITE_ONLY
            | SHARED_IMAGE_USAGE_WEBGPU_READ
            | SHARED_IMAGE_USAGE_HIGH_PERFORMANCE_GPU;
        assert!(usage_a == usage_b);
        assert!(usage_a != usage_c);
        assert!(usage_a != usage_d);
    }

    #[test]
    fn explicit_casting() {
        // Explicit creation from raw bits of a uint32_t.
        let explicit_constructor_set = SharedImageUsageSet::from_mask(0b101);
        assert!(explicit_constructor_set
            .has_all(SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_DISPLAY_READ));
    }

    #[test]
    fn combinations() {
        // usage_i != 0 keeps the loops inside the valid bits.
        let mut usage_i: u32 = 1;
        while usage_i != 0 && usage_i <= LAST_SHARED_IMAGE_USAGE.bits() {
            let mut set_combine_two = SharedImageUsageSet::from(SharedImageUsage(usage_i));
            let mut usage_j: u32 = 1;
            while usage_j != 0 && usage_j <= LAST_SHARED_IMAGE_USAGE.bits() {
                set_combine_two.put_all(SharedImageUsage(usage_j).into());
                assert!(
                    set_combine_two.has_all(SharedImageUsage(usage_j) | SharedImageUsage(usage_i))
                );
                usage_j <<= 1;
            }
            usage_i <<= 1;
        }
    }
}
