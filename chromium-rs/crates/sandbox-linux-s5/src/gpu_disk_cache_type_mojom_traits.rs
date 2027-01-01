// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/gpu_disk_cache_type_mojom_traits.{h,cc}`: the traits
//! that convert the disk cache types and handles to and from their mojom form.
//!
//! The mojom types of `gpu/ipc/common/gpu_disk_cache_type.mojom` are not
//! generated in `chromium-mojom`. The [`mojom`] module here writes them as the
//! generator writes them, from that `.mojom` file.
//!
//! The C++ `base::IdType` handles are null when they hold the smallest
//! `int32_t`. The native handles of `gpu_command_buffer_s14` keep that value.

use gpu_command_buffer_s14::gpu_disk_cache_type::{
    GpuDiskCacheDawnGraphiteHandle, GpuDiskCacheDawnWebGPUHandle, GpuDiskCacheGlShaderHandle,
    GpuDiskCacheHandle, GpuDiskCacheType,
};

/// The mojom types of `gpu/ipc/common/gpu_disk_cache_type.mojom`.
#[allow(non_camel_case_types)]
pub mod mojom {
    /// `gpu.mojom.GpuDiskCacheType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GpuDiskCacheType {
        kGlShaders,
        kDawnWebGPU,
        kDawnGraphite,
    }

    /// `gpu.mojom.GpuDiskCacheGlShaderHandle`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct GpuDiskCacheGlShaderHandle {
        pub value: i32,
    }

    /// `gpu.mojom.GpuDiskCacheDawnWebGPUHandle`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct GpuDiskCacheDawnWebGPUHandle {
        pub value: i32,
    }

    /// `gpu.mojom.GpuDiskCacheDawnGraphiteHandle`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct GpuDiskCacheDawnGraphiteHandle {
        pub value: i32,
    }

    /// `gpu.mojom.GpuDiskCacheHandle`, the union of the three handles.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GpuDiskCacheHandle {
        GlShaderHandle(GpuDiskCacheGlShaderHandle),
        DawnWebgpuHandle(GpuDiskCacheDawnWebGPUHandle),
        DawnGraphiteHandle(GpuDiskCacheDawnGraphiteHandle),
    }

    /// `GpuDiskCacheHandleDataView::Tag`: which member of the union is set.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GpuDiskCacheHandleTag {
        kGlShaderHandle,
        kDawnWebgpuHandle,
        kDawnGraphiteHandle,
    }
}

/// `EnumTraits<gpu::mojom::GpuDiskCacheType, gpu::GpuDiskCacheType>::ToMojom`.
pub fn gpu_disk_cache_type_to_mojom(
    gpu_disk_cache_type: GpuDiskCacheType,
) -> mojom::GpuDiskCacheType {
    match gpu_disk_cache_type {
        GpuDiskCacheType::GlShaders => mojom::GpuDiskCacheType::kGlShaders,
        GpuDiskCacheType::DawnWebGPU => mojom::GpuDiskCacheType::kDawnWebGPU,
        GpuDiskCacheType::DawnGraphite => mojom::GpuDiskCacheType::kDawnGraphite,
    }
}

/// `EnumTraits<gpu::mojom::GpuDiskCacheType, gpu::GpuDiskCacheType>::FromMojom`.
pub fn gpu_disk_cache_type_from_mojom(input: mojom::GpuDiskCacheType) -> GpuDiskCacheType {
    match input {
        mojom::GpuDiskCacheType::kGlShaders => GpuDiskCacheType::GlShaders,
        mojom::GpuDiskCacheType::kDawnWebGPU => GpuDiskCacheType::DawnWebGPU,
        mojom::GpuDiskCacheType::kDawnGraphite => GpuDiskCacheType::DawnGraphite,
    }
}

/// The traits of one of the struct handles, which are all the same in C++ as
/// `internal::GpuDiskCacheHandleMojomTraitsHelper`. The native handle holds an
/// `int32_t` that is null at `i32::MIN`.
pub trait StructHandle: Copy {
    /// `IsNull`: whether the handle holds the null value.
    fn is_null(&self) -> bool;
    /// `SetToNull`: the default handle, which is the null value.
    fn null() -> Self;
    /// `Read`: the handle of a mojom struct value.
    fn from_mojom(value: i32) -> Self;
    /// `value`: the integer that the handle wraps.
    fn value(&self) -> i32;
}

macro_rules! struct_handle {
    ($native:ty) => {
        impl StructHandle for $native {
            fn is_null(&self) -> bool {
                <$native>::value(*self) == i32::MIN
            }
            fn null() -> Self {
                <$native>::INVALID
            }
            fn from_mojom(value: i32) -> Self {
                <$native>::new(value)
            }
            fn value(&self) -> i32 {
                <$native>::value(*self)
            }
        }
    };
}

struct_handle!(GpuDiskCacheGlShaderHandle);
struct_handle!(GpuDiskCacheDawnWebGPUHandle);
struct_handle!(GpuDiskCacheDawnGraphiteHandle);

/// `StructTraits<...GpuDiskCacheGlShaderHandleDataView, ...>::IsNull`, and the
/// same for the other two handle types.
pub fn handle_is_null<H: StructHandle>(handle: &H) -> bool {
    handle.is_null()
}

/// `SetToNull` of a struct handle.
pub fn handle_set_to_null<H: StructHandle>() -> H {
    H::null()
}

/// `Read` of a struct handle: the handle of the mojom `value`.
pub fn handle_read<H: StructHandle>(value: i32) -> H {
    H::from_mojom(value)
}

/// `value(input)` of a struct handle: the wrapped integer.
pub fn handle_value<H: StructHandle>(handle: &H) -> i32 {
    handle.value()
}

/// `UnionTraits<GpuDiskCacheHandleDataView, GpuDiskCacheHandle>::IsNull`: the
/// variant holds `std::monostate`.
pub fn union_is_null(handle: &GpuDiskCacheHandle) -> bool {
    matches!(handle, GpuDiskCacheHandle::Monostate)
}

/// `UnionTraits<...>::SetToNull`: the default variant, `std::monostate`.
pub fn union_set_to_null() -> GpuDiskCacheHandle {
    GpuDiskCacheHandle::Monostate
}

/// `UnionTraits<...>::Read`: the native handle of a mojom union value.
pub fn union_read(input: mojom::GpuDiskCacheHandle) -> GpuDiskCacheHandle {
    match input {
        mojom::GpuDiskCacheHandle::GlShaderHandle(handle) => {
            GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(handle.value))
        }
        mojom::GpuDiskCacheHandle::DawnWebgpuHandle(handle) => {
            GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(handle.value))
        }
        mojom::GpuDiskCacheHandle::DawnGraphiteHandle(handle) => {
            GpuDiskCacheHandle::DawnGraphite(GpuDiskCacheDawnGraphiteHandle::new(handle.value))
        }
    }
}

/// `UnionTraits<...>::GetTag`: the tag of the variant.
///
/// The C++ code DCHECKs that the handle is not `std::monostate`, and then gives
/// the Graphite tag. The same is done here, with `debug_assert!`.
pub fn union_get_tag(handle: &GpuDiskCacheHandle) -> mojom::GpuDiskCacheHandleTag {
    match handle {
        GpuDiskCacheHandle::GlShader(_) => mojom::GpuDiskCacheHandleTag::kGlShaderHandle,
        GpuDiskCacheHandle::DawnWebGPU(_) => mojom::GpuDiskCacheHandleTag::kDawnWebgpuHandle,
        GpuDiskCacheHandle::Monostate | GpuDiskCacheHandle::DawnGraphite(_) => {
            debug_assert!(
                matches!(handle, GpuDiskCacheHandle::DawnGraphite(_)),
                "the handle of a mojom union is not null"
            );
            mojom::GpuDiskCacheHandleTag::kDawnGraphiteHandle
        }
    }
}

/// `UnionTraits<...>::gl_shader_handle`. The C++ `std::get` throws for another
/// variant, and the port gives `None` for it.
pub fn union_gl_shader_handle(handle: &GpuDiskCacheHandle) -> Option<GpuDiskCacheGlShaderHandle> {
    match handle {
        GpuDiskCacheHandle::GlShader(handle) => Some(*handle),
        _ => None,
    }
}

/// `UnionTraits<...>::dawn_webgpu_handle`. `None` for another variant.
pub fn union_dawn_webgpu_handle(
    handle: &GpuDiskCacheHandle,
) -> Option<GpuDiskCacheDawnWebGPUHandle> {
    match handle {
        GpuDiskCacheHandle::DawnWebGPU(handle) => Some(*handle),
        _ => None,
    }
}

/// `UnionTraits<...>::dawn_graphite_handle`. `None` for another variant.
pub fn union_dawn_graphite_handle(
    handle: &GpuDiskCacheHandle,
) -> Option<GpuDiskCacheDawnGraphiteHandle> {
    match handle {
        GpuDiskCacheHandle::DawnGraphite(handle) => Some(*handle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_map_one_to_one() {
        let pairs = [
            (
                GpuDiskCacheType::GlShaders,
                mojom::GpuDiskCacheType::kGlShaders,
            ),
            (
                GpuDiskCacheType::DawnWebGPU,
                mojom::GpuDiskCacheType::kDawnWebGPU,
            ),
            (
                GpuDiskCacheType::DawnGraphite,
                mojom::GpuDiskCacheType::kDawnGraphite,
            ),
        ];
        for (native, mojom_value) in pairs {
            assert_eq!(gpu_disk_cache_type_to_mojom(native), mojom_value);
            assert_eq!(gpu_disk_cache_type_from_mojom(mojom_value), native);
        }
    }

    #[test]
    fn struct_handles_are_null_only_at_the_smallest_integer() {
        let null: GpuDiskCacheGlShaderHandle = handle_set_to_null();
        assert!(handle_is_null(&null));
        assert_eq!(handle_value(&null), i32::MIN);
        let handle: GpuDiskCacheDawnWebGPUHandle = handle_read(5);
        assert!(!handle_is_null(&handle));
        assert_eq!(handle_value(&handle), 5);
        // A reserved handle like -1 is not null.
        let reserved: GpuDiskCacheGlShaderHandle = handle_read(-1);
        assert!(!handle_is_null(&reserved));
        let graphite: GpuDiskCacheDawnGraphiteHandle = handle_read(i32::MIN);
        assert!(handle_is_null(&graphite));
    }

    #[test]
    fn union_null_and_tags() {
        assert!(union_is_null(&union_set_to_null()));
        let gl = GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(3));
        assert!(!union_is_null(&gl));
        assert_eq!(
            union_get_tag(&gl),
            mojom::GpuDiskCacheHandleTag::kGlShaderHandle
        );
        let webgpu = GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(4));
        assert_eq!(
            union_get_tag(&webgpu),
            mojom::GpuDiskCacheHandleTag::kDawnWebgpuHandle
        );
        let graphite = GpuDiskCacheHandle::DawnGraphite(GpuDiskCacheDawnGraphiteHandle::new(6));
        assert_eq!(
            union_get_tag(&graphite),
            mojom::GpuDiskCacheHandleTag::kDawnGraphiteHandle
        );
    }

    #[test]
    fn union_read_keeps_the_member_and_its_value() {
        let input =
            mojom::GpuDiskCacheHandle::DawnWebgpuHandle(mojom::GpuDiskCacheDawnWebGPUHandle {
                value: 42,
            });
        let native = union_read(input);
        assert_eq!(
            native,
            GpuDiskCacheHandle::DawnWebGPU(GpuDiskCacheDawnWebGPUHandle::new(42))
        );
        assert_eq!(
            union_dawn_webgpu_handle(&native).map(|h| h.value()),
            Some(42)
        );
        // Another member gives no handle, where the C++ std::get would throw.
        assert_eq!(union_gl_shader_handle(&native), None);
        assert_eq!(union_dawn_graphite_handle(&native), None);
    }

    #[test]
    fn union_accessors_for_each_variant() {
        let gl = GpuDiskCacheHandle::GlShader(GpuDiskCacheGlShaderHandle::new(-1));
        assert_eq!(union_gl_shader_handle(&gl).map(|h| h.value()), Some(-1));
        let graphite = GpuDiskCacheHandle::DawnGraphite(GpuDiskCacheDawnGraphiteHandle::new(8));
        assert_eq!(
            union_dawn_graphite_handle(&graphite).map(|h| h.value()),
            Some(8)
        );
        assert_eq!(union_dawn_webgpu_handle(&graphite), None);
    }
}
