// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/viz/public/cpp/compositing/returned_resource_mojom_traits.h`: the
//! struct conversions of `viz::ReturnedResource`.
//!
//! The getters are the values that the serializer reads. The read is
//! [`read`], written against [`ReturnedResourceDataView`], which the data view
//! of the generated `viz::mojom::ReturnedResource` implements: the generated
//! type is in `chromium-mojom`, but its data view is not.

use chromium_base::feature::FeatureList;
use components_viz_s2::resource_id::ResourceId;
use components_viz_s4::returned_resource::ReturnedResource;
use gpu_command_buffer_client_s1::client_shared_image::SharedImageExportResult;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;

/// `StructTraits<...>::id`.
pub fn id(resource: &ReturnedResource) -> &ResourceId {
    &resource.id
}

/// `StructTraits<...>::shared_image_export_result`.
pub fn shared_image_export_result(resource: &ReturnedResource) -> &SharedImageExportResult {
    &resource.shared_image_export_result
}

/// `StructTraits<...>::release_fence`: a copy of the fence, as `Clone()` makes
/// it.
pub fn release_fence(resource: &ReturnedResource, features: &FeatureList) -> GpuFenceHandle {
    resource.release_fence.clone_handle(features)
}

/// `StructTraits<...>::count`.
pub fn count(resource: &ReturnedResource) -> i32 {
    resource.count
}

/// `StructTraits<...>::lost`.
pub fn lost(resource: &ReturnedResource) -> bool {
    resource.lost
}

/// The data view of the generated `viz::mojom::ReturnedResource`.
pub trait ReturnedResourceDataView {
    /// `ReadSharedImageExportResult`: `None` if the message does not carry a
    /// valid one.
    fn read_shared_image_export_result(&self) -> Option<SharedImageExportResult>;

    /// `ReadReleaseFence`: `None` if the fence does not read. A null fence in
    /// the message is the null [`GpuFenceHandle`].
    fn read_release_fence(&self) -> Option<GpuFenceHandle>;

    /// `ReadId`: `None` if the id does not read.
    fn read_id(&self) -> Option<ResourceId>;

    /// `count()`.
    fn count(&self) -> i32;

    /// `lost()`.
    fn lost(&self) -> bool;
}

/// `StructTraits<...>::Read`. `None` when one of the three reads fails; the C++
/// returns false then.
pub fn read(data: &impl ReturnedResourceDataView) -> Option<ReturnedResource> {
    let shared_image_export_result = data.read_shared_image_export_result()?;
    let release_fence = data.read_release_fence()?;
    let id = data.read_id()?;
    Some(ReturnedResource {
        id,
        shared_image_export_result,
        release_fence,
        count: data.count(),
        lost: data.lost(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view whose three reads may fail.
    struct FakeDataView {
        export: Option<SharedImageExportResult>,
        fence_reads: bool,
        id: Option<ResourceId>,
        count: i32,
        lost: bool,
    }

    impl ReturnedResourceDataView for FakeDataView {
        fn read_shared_image_export_result(&self) -> Option<SharedImageExportResult> {
            self.export.clone()
        }

        fn read_release_fence(&self) -> Option<GpuFenceHandle> {
            self.fence_reads.then(GpuFenceHandle::default)
        }

        fn read_id(&self) -> Option<ResourceId> {
            self.id
        }

        fn count(&self) -> i32 {
            self.count
        }

        fn lost(&self) -> bool {
            self.lost
        }
    }

    fn valid_data(id: ResourceId) -> FakeDataView {
        FakeDataView {
            export: Some(SharedImageExportResult::create_empty_result()),
            fence_reads: true,
            id: Some(id),
            count: 3,
            lost: true,
        }
    }

    #[test]
    fn read_copies_every_field() {
        let id = ResourceId::new(7);
        let resource = read(&valid_data(id)).expect("valid data reads");
        assert_eq!(*super::id(&resource), id);
        assert_eq!(
            *shared_image_export_result(&resource),
            SharedImageExportResult::create_empty_result()
        );
        assert!(release_fence(&resource, &FeatureList::default()).is_null());
        assert_eq!(super::count(&resource), 3);
        assert!(super::lost(&resource));
    }

    #[test]
    fn read_fails_when_one_read_fails() {
        let mut data = valid_data(ResourceId::new(7));
        data.export = None;
        assert!(read(&data).is_none());

        let mut data = valid_data(ResourceId::new(7));
        data.fence_reads = false;
        assert!(read(&data).is_none());

        let mut data = valid_data(ResourceId::new(7));
        data.id = None;
        assert!(read(&data).is_none());
    }
}
