// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/ipc/common/gpu_disk_cache_type.{h,cc}.
//!
//! `base::IdType` is in no crate. Each handle here is a newtype over the
//! `int32_t` that the C++ `IdType` wraps. Only `value()` and comparisons are
//! used.

use std::fmt;

/// `GpuDiskCacheType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GpuDiskCacheType {
    GlShaders,
    DawnWebGPU,
    DawnGraphite,
}

impl fmt::Display for GpuDiskCacheType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            GpuDiskCacheType::GlShaders => "gpu::GpuDiskCacheType::kGlShaders",
            GpuDiskCacheType::DawnWebGPU => "gpu::GpuDiskCacheType::kDawnWebGPU",
            GpuDiskCacheType::DawnGraphite => "gpu::GpuDiskCacheType::kDawnGraphite",
        };
        f.write_str(name)
    }
}

/// `kGpuDiskCacheTypes`: the types that are listed. DawnGraphite is not.
pub const GPU_DISK_CACHE_TYPES: [GpuDiskCacheType; 2] =
    [GpuDiskCacheType::GlShaders, GpuDiskCacheType::DawnWebGPU];

/// `GetGpuDiskCacheSubdir`.
pub fn get_gpu_disk_cache_subdir(cache_type: GpuDiskCacheType) -> &'static str {
    match cache_type {
        GpuDiskCacheType::GlShaders => "GPUCache",
        GpuDiskCacheType::DawnWebGPU => "DawnWebGPUCache",
        GpuDiskCacheType::DawnGraphite => "DawnGraphiteCache",
    }
}

/// The smallest value of a handle, which is `std::numeric_limits<int32_t>::min()`.
const INVALID_HANDLE_VALUE: i32 = i32::MIN;

macro_rules! disk_cache_handle {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct $name(i32);

        impl $name {
            /// Wraps a value. Values below 1 are reserved, but are still valid
            /// handles, as in the C++ `IdType`.
            pub const fn new(value: i32) -> Self {
                $name(value)
            }

            /// The wrapped value.
            pub const fn value(self) -> i32 {
                self.0
            }

            /// The invalid value of the handle type.
            pub const INVALID: $name = $name(INVALID_HANDLE_VALUE);
        }
    };
}

disk_cache_handle!(
    /// `GpuDiskCacheGlShaderHandle`.
    GpuDiskCacheGlShaderHandle
);
disk_cache_handle!(
    /// `GpuDiskCacheDawnWebGPUHandle`.
    GpuDiskCacheDawnWebGPUHandle
);
disk_cache_handle!(
    /// `GpuDiskCacheDawnGraphiteHandle`.
    GpuDiskCacheDawnGraphiteHandle
);

/// `GpuDiskCacheHandle`: a `std::variant` of the handle types. The default is
/// `std::monostate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GpuDiskCacheHandle {
    #[default]
    Monostate,
    GlShader(GpuDiskCacheGlShaderHandle),
    DawnWebGPU(GpuDiskCacheDawnWebGPUHandle),
    DawnGraphite(GpuDiskCacheDawnGraphiteHandle),
}

/// `GetHandleType`. The C++ DCHECKs that the handle is not `std::monostate`, and
/// then returns `kDawnGraphite`.
pub fn get_handle_type(handle: &GpuDiskCacheHandle) -> GpuDiskCacheType {
    match handle {
        GpuDiskCacheHandle::GlShader(_) => GpuDiskCacheType::GlShaders,
        GpuDiskCacheHandle::DawnWebGPU(_) => GpuDiskCacheType::DawnWebGPU,
        GpuDiskCacheHandle::Monostate => {
            debug_assert!(false, "GetHandleType of an empty handle");
            GpuDiskCacheType::DawnGraphite
        }
        GpuDiskCacheHandle::DawnGraphite(_) => GpuDiskCacheType::DawnGraphite,
    }
}

/// `GetHandleValue`. Returns `None` for `std::monostate`, where the C++
/// `std::get` throws `std::bad_variant_access`.
pub fn get_handle_value(handle: &GpuDiskCacheHandle) -> Option<i32> {
    match handle {
        GpuDiskCacheHandle::GlShader(handle) => Some(handle.value()),
        GpuDiskCacheHandle::DawnWebGPU(handle) => Some(handle.value()),
        GpuDiskCacheHandle::DawnGraphite(handle) => Some(handle.value()),
        GpuDiskCacheHandle::Monostate => None,
    }
}

impl fmt::Display for GpuDiskCacheHandle {
    /// `operator<<`. The C++ throws for `std::monostate`. Here it is written as
    /// `monostate`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuDiskCacheHandle::GlShader(handle) => write!(f, "GlShaderHandle({})", handle.value()),
            GpuDiskCacheHandle::DawnWebGPU(handle) => {
                write!(f, "DawnWebGPUHandle({})", handle.value())
            }
            GpuDiskCacheHandle::DawnGraphite(handle) => {
                write!(f, "DawnGraphiteHandle({})", handle.value())
            }
            GpuDiskCacheHandle::Monostate => f.write_str("monostate"),
        }
    }
}

/// The handle that the display compositor uses.
pub const DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE: GpuDiskCacheGlShaderHandle =
    GpuDiskCacheGlShaderHandle::new(-1);
/// The handle that the GR shader cache uses.
pub const GR_SHADER_GPU_DISK_CACHE_HANDLE: GpuDiskCacheGlShaderHandle =
    GpuDiskCacheGlShaderHandle::new(-2);
/// The handle that Graphite Dawn uses.
pub const GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE: GpuDiskCacheDawnGraphiteHandle =
    GpuDiskCacheDawnGraphiteHandle::new(-3);

/// `IsReservedGpuDiskCacheHandle`.
pub fn is_reserved_gpu_disk_cache_handle(handle: &GpuDiskCacheHandle) -> bool {
    match handle {
        GpuDiskCacheHandle::GlShader(gl_shader) => {
            *gl_shader == DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE
                || *gl_shader == GR_SHADER_GPU_DISK_CACHE_HANDLE
        }
        GpuDiskCacheHandle::DawnGraphite(dawn_graphite) => {
            *dawn_graphite == GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdirectories() {
        assert_eq!(
            get_gpu_disk_cache_subdir(GpuDiskCacheType::GlShaders),
            "GPUCache"
        );
        assert_eq!(
            get_gpu_disk_cache_subdir(GpuDiskCacheType::DawnWebGPU),
            "DawnWebGPUCache"
        );
        assert_eq!(
            get_gpu_disk_cache_subdir(GpuDiskCacheType::DawnGraphite),
            "DawnGraphiteCache"
        );
    }

    #[test]
    fn listed_types() {
        assert_eq!(
            GPU_DISK_CACHE_TYPES,
            [GpuDiskCacheType::GlShaders, GpuDiskCacheType::DawnWebGPU]
        );
    }

    #[test]
    fn type_names_for_display() {
        assert_eq!(
            GpuDiskCacheType::DawnGraphite.to_string(),
            "gpu::GpuDiskCacheType::kDawnGraphite"
        );
    }

    #[test]
    fn handle_type_and_value() {
        let gl = GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(7));
        assert_eq!(get_handle_type(&gl), GpuDiskCacheType::GlShaders);
        assert_eq!(get_handle_value(&gl), Some(7));

        let webgpu = GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(8));
        assert_eq!(get_handle_type(&webgpu), GpuDiskCacheType::DawnWebGPU);
        assert_eq!(get_handle_value(&webgpu), Some(8));

        let graphite = GpuDiskCacheHandle::DawnGraphite(GpuDiskCacheDawnGraphiteHandle::new(9));
        assert_eq!(get_handle_type(&graphite), GpuDiskCacheType::DawnGraphite);
        assert_eq!(get_handle_value(&graphite), Some(9));

        assert_eq!(get_handle_value(&GpuDiskCacheHandle::Monostate), None);
    }

    #[test]
    fn handle_display() {
        let gl = GpuDiskCacheHandle::GlShader(DISPLAY_COMPOSITOR_GPU_DISK_CACHE_HANDLE);
        assert_eq!(gl.to_string(), "GlShaderHandle(-1)");
        let graphite = GpuDiskCacheHandle::DawnGraphite(GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE);
        assert_eq!(graphite.to_string(), "DawnGraphiteHandle(-3)");
    }

    #[test]
    fn reserved_handles() {
        let gr = GpuDiskCacheHandle::GlShader(GR_SHADER_GPU_DISK_CACHE_HANDLE);
        assert!(is_reserved_gpu_disk_cache_handle(&gr));
        let graphite = GpuDiskCacheHandle::DawnGraphite(GRAPHITE_DAWN_GPU_DISK_CACHE_HANDLE);
        assert!(is_reserved_gpu_disk_cache_handle(&graphite));

        // The first generated value is not reserved, and Dawn WebGPU is never reserved.
        let first = GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(1));
        assert!(!is_reserved_gpu_disk_cache_handle(&first));
        let webgpu = GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(-1));
        assert!(!is_reserved_gpu_disk_cache_handle(&webgpu));
        assert!(!is_reserved_gpu_disk_cache_handle(
            &GpuDiskCacheHandle::Monostate
        ));
    }

    #[test]
    fn invalid_handle_is_the_minimum() {
        assert_eq!(GpuDiskCacheGlShaderHandle::INVALID.value(), i32::MIN);
    }
}
