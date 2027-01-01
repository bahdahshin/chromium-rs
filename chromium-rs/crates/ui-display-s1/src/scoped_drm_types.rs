// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/ozone/platform/drm/common/scoped_drm_types.{h,cc}`.
//!
//! The C++ names `std::unique_ptr` types whose deleters call libdrm
//! (`drmModeFreeResources` and the like). libdrm is a system library, and the
//! objects it returns are C pointers that safe Rust cannot hold. So:
//!
//! - [`DrmObject`] is an opaque handle to one of those objects.
//! - [`DrmFreeFunctions`] is the set of libdrm free functions. The caller
//!   supplies it, as a trait object.
//! - Each deleter struct calls one of these functions from its [`Deleter::delete`].
//! - [`ScopedPtr`] is the `std::unique_ptr` of the C++ code: it owns an optional
//!   value, and gives it to its deleter when it is dropped or reset.
//!
//! The three `base::FreeDeleter` types (`drm_color_lut`, `drm_color_ctm` and
//! `drm_hdr_output_metadata`) are released with [`FreeDeleter`]. In C++ that is
//! `free(3)`. Here it drops the handle, and the code that made the handle owns
//! its memory.

use std::rc::Rc;

/// An opaque handle to a libdrm object, such as a `drmModeRes` pointer. Its
/// meaning belongs to the [`DrmFreeFunctions`] that the caller supplies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DrmObject(pub u64);

/// The libdrm functions that free the objects of this file. Each is the
/// `drmModeFree...` call of the same deleter.
pub trait DrmFreeFunctions {
    /// `drmModeFreeResources`.
    fn free_resources(&self, resources: DrmObject);
    /// `drmModeFreeConnector`.
    fn free_connector(&self, connector: DrmObject);
    /// `drmModeFreeCrtc`.
    fn free_crtc(&self, crtc: DrmObject);
    /// `drmModeFreeEncoder`.
    fn free_encoder(&self, encoder: DrmObject);
    /// `drmModeFreeObjectProperties`.
    fn free_object_properties(&self, properties: DrmObject);
    /// `drmModeFreePlane`.
    fn free_plane(&self, plane: DrmObject);
    /// `drmModeFreePlaneResources`.
    fn free_plane_resources(&self, plane_resources: DrmObject);
    /// `drmModeFreeProperty`.
    fn free_property(&self, property: DrmObject);
    /// `drmModeAtomicFree`.
    fn free_atomic_req(&self, request: DrmObject);
    /// `drmModeFreePropertyBlob`.
    fn free_property_blob(&self, property_blob: DrmObject);
    /// `drmModeFreeFB`.
    fn free_framebuffer(&self, framebuffer: DrmObject);
    /// `drmFreeVersion`.
    fn free_version(&self, version: DrmObject);
}

/// `std::default_delete`-like deleter: gives the value to the owner's function.
pub trait Deleter<T> {
    /// Releases `value`.
    fn delete(&self, value: T);
}

/// `std::unique_ptr<T, D>`: owns an optional value, and gives it to its deleter
/// when it is reset or dropped. A null pointer is `None`.
pub struct ScopedPtr<T, D: Deleter<T>> {
    value: Option<T>,
    deleter: D,
}

impl<T, D: Deleter<T>> ScopedPtr<T, D> {
    /// `unique_ptr(ptr, deleter)`.
    pub fn new(value: Option<T>, deleter: D) -> Self {
        Self { value, deleter }
    }

    /// `get()`: the owned value, if any.
    pub fn get(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// `release()`: takes the value out. The deleter is not called.
    pub fn release(&mut self) -> Option<T> {
        self.value.take()
    }

    /// `reset(ptr)`: replaces the value, and gives the old one to the deleter.
    pub fn reset(&mut self, value: Option<T>) {
        let old = std::mem::replace(&mut self.value, value);
        if let Some(old) = old {
            self.deleter.delete(old);
        }
    }
}

impl<T, D: Deleter<T>> Drop for ScopedPtr<T, D> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            self.deleter.delete(value);
        }
    }
}

/// `base::FreeDeleter`: `free(3)` in C++. Here the handle is dropped. See the
/// module documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FreeDeleter;

impl<T> Deleter<T> for FreeDeleter {
    fn delete(&self, value: T) {
        drop(value);
    }
}

/// Defines a deleter struct that calls one function of [`DrmFreeFunctions`].
macro_rules! drm_deleter {
    ($(#[$doc:meta])* $name:ident, $method:ident) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $name(pub Rc<dyn DrmFreeFunctions>);

        impl Deleter<DrmObject> for $name {
            fn delete(&self, value: DrmObject) {
                self.0.$method(value);
            }
        }
    };
}

drm_deleter!(
    /// `DrmResourcesDeleter`: `drmModeFreeResources`.
    DrmResourcesDeleter,
    free_resources
);
drm_deleter!(
    /// `DrmConnectorDeleter`: `drmModeFreeConnector`.
    DrmConnectorDeleter,
    free_connector
);
drm_deleter!(
    /// `DrmCrtcDeleter`: `drmModeFreeCrtc`.
    DrmCrtcDeleter,
    free_crtc
);
drm_deleter!(
    /// `DrmEncoderDeleter`: `drmModeFreeEncoder`.
    DrmEncoderDeleter,
    free_encoder
);
drm_deleter!(
    /// `DrmObjectPropertiesDeleter`: `drmModeFreeObjectProperties`.
    DrmObjectPropertiesDeleter,
    free_object_properties
);
drm_deleter!(
    /// `DrmPlaneDeleter`: `drmModeFreePlane`.
    DrmPlaneDeleter,
    free_plane
);
drm_deleter!(
    /// `DrmPlaneResDeleter`: `drmModeFreePlaneResources`.
    DrmPlaneResDeleter,
    free_plane_resources
);
drm_deleter!(
    /// `DrmPropertyDeleter`: `drmModeFreeProperty`.
    DrmPropertyDeleter,
    free_property
);
drm_deleter!(
    /// `DrmAtomicReqDeleter`: `drmModeAtomicFree`.
    DrmAtomicReqDeleter,
    free_atomic_req
);
drm_deleter!(
    /// `DrmPropertyBlobDeleter`: `drmModeFreePropertyBlob`.
    DrmPropertyBlobDeleter,
    free_property_blob
);
drm_deleter!(
    /// `DrmFramebufferDeleter`: `drmModeFreeFB`.
    DrmFramebufferDeleter,
    free_framebuffer
);
drm_deleter!(
    /// `DrmVersionDeleter`: `drmFreeVersion`.
    DrmVersionDeleter,
    free_version
);

/// `ScopedDrmResourcesPtr`.
pub type ScopedDrmResourcesPtr = ScopedPtr<DrmObject, DrmResourcesDeleter>;
/// `ScopedDrmConnectorPtr`.
pub type ScopedDrmConnectorPtr = ScopedPtr<DrmObject, DrmConnectorDeleter>;
/// `ScopedDrmCrtcPtr`.
pub type ScopedDrmCrtcPtr = ScopedPtr<DrmObject, DrmCrtcDeleter>;
/// `ScopedDrmEncoderPtr`.
pub type ScopedDrmEncoderPtr = ScopedPtr<DrmObject, DrmEncoderDeleter>;
/// `ScopedDrmObjectPropertyPtr`.
pub type ScopedDrmObjectPropertyPtr = ScopedPtr<DrmObject, DrmObjectPropertiesDeleter>;
/// `ScopedDrmPlanePtr`.
pub type ScopedDrmPlanePtr = ScopedPtr<DrmObject, DrmPlaneDeleter>;
/// `ScopedDrmPlaneResPtr`.
pub type ScopedDrmPlaneResPtr = ScopedPtr<DrmObject, DrmPlaneResDeleter>;
/// `ScopedDrmPropertyPtr`.
pub type ScopedDrmPropertyPtr = ScopedPtr<DrmObject, DrmPropertyDeleter>;
/// `ScopedDrmAtomicReqPtr`.
pub type ScopedDrmAtomicReqPtr = ScopedPtr<DrmObject, DrmAtomicReqDeleter>;
/// `ScopedDrmPropertyBlobPtr`.
pub type ScopedDrmPropertyBlobPtr = ScopedPtr<DrmObject, DrmPropertyBlobDeleter>;
/// `ScopedDrmFramebufferPtr`.
pub type ScopedDrmFramebufferPtr = ScopedPtr<DrmObject, DrmFramebufferDeleter>;
/// `ScopedDrmVersionPtr`.
pub type ScopedDrmVersionPtr = ScopedPtr<DrmObject, DrmVersionDeleter>;
/// `ScopedDrmColorLutPtr`: released with `free(3)` in C++.
pub type ScopedDrmColorLutPtr = ScopedPtr<DrmObject, FreeDeleter>;
/// `ScopedDrmColorCtmPtr`: released with `free(3)` in C++.
pub type ScopedDrmColorCtmPtr = ScopedPtr<DrmObject, FreeDeleter>;
/// `ScopedDrmHdrOutputMetadataPtr`: released with `free(3)` in C++.
pub type ScopedDrmHdrOutputMetadataPtr = ScopedPtr<DrmObject, FreeDeleter>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls in order, as the libdrm functions would be made.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<(&'static str, u64)>>,
    }

    impl Recorder {
        fn record(&self, name: &'static str, object: DrmObject) {
            self.calls.borrow_mut().push((name, object.0));
        }
    }

    impl DrmFreeFunctions for Recorder {
        fn free_resources(&self, o: DrmObject) {
            self.record("resources", o);
        }
        fn free_connector(&self, o: DrmObject) {
            self.record("connector", o);
        }
        fn free_crtc(&self, o: DrmObject) {
            self.record("crtc", o);
        }
        fn free_encoder(&self, o: DrmObject) {
            self.record("encoder", o);
        }
        fn free_object_properties(&self, o: DrmObject) {
            self.record("object_properties", o);
        }
        fn free_plane(&self, o: DrmObject) {
            self.record("plane", o);
        }
        fn free_plane_resources(&self, o: DrmObject) {
            self.record("plane_resources", o);
        }
        fn free_property(&self, o: DrmObject) {
            self.record("property", o);
        }
        fn free_atomic_req(&self, o: DrmObject) {
            self.record("atomic_req", o);
        }
        fn free_property_blob(&self, o: DrmObject) {
            self.record("property_blob", o);
        }
        fn free_framebuffer(&self, o: DrmObject) {
            self.record("framebuffer", o);
        }
        fn free_version(&self, o: DrmObject) {
            self.record("version", o);
        }
    }

    #[test]
    fn dropping_a_scoped_pointer_calls_its_free_function() {
        let recorder = Rc::new(Recorder::default());
        {
            let _resources = ScopedDrmResourcesPtr::new(
                Some(DrmObject(1)),
                DrmResourcesDeleter(recorder.clone()),
            );
            let _plane =
                ScopedDrmPlanePtr::new(Some(DrmObject(2)), DrmPlaneDeleter(recorder.clone()));
        }
        assert_eq!(
            *recorder.calls.borrow(),
            vec![("plane", 2), ("resources", 1)]
        );
    }

    #[test]
    fn a_null_pointer_is_not_freed() {
        let recorder = Rc::new(Recorder::default());
        drop(ScopedDrmVersionPtr::new(
            None,
            DrmVersionDeleter(recorder.clone()),
        ));
        assert!(recorder.calls.borrow().is_empty());
    }

    #[test]
    fn reset_frees_the_old_value_and_keeps_the_new_one() {
        let recorder = Rc::new(Recorder::default());
        let mut ptr = ScopedDrmFramebufferPtr::new(
            Some(DrmObject(7)),
            DrmFramebufferDeleter(recorder.clone()),
        );
        ptr.reset(Some(DrmObject(8)));
        assert_eq!(ptr.get(), Some(&DrmObject(8)));
        assert_eq!(*recorder.calls.borrow(), vec![("framebuffer", 7)]);
        ptr.reset(None);
        assert_eq!(
            *recorder.calls.borrow(),
            vec![("framebuffer", 7), ("framebuffer", 8)]
        );
    }

    #[test]
    fn release_takes_the_value_without_freeing_it() {
        let recorder = Rc::new(Recorder::default());
        let mut ptr = ScopedDrmCrtcPtr::new(Some(DrmObject(3)), DrmCrtcDeleter(recorder.clone()));
        assert_eq!(ptr.release(), Some(DrmObject(3)));
        assert_eq!(ptr.get(), None);
        drop(ptr);
        assert!(recorder.calls.borrow().is_empty());
    }

    #[test]
    fn every_deleter_calls_its_own_function() {
        let recorder = Rc::new(Recorder::default());
        let deleters: Vec<Box<dyn Deleter<DrmObject>>> = vec![
            Box::new(DrmConnectorDeleter(recorder.clone())),
            Box::new(DrmEncoderDeleter(recorder.clone())),
            Box::new(DrmObjectPropertiesDeleter(recorder.clone())),
            Box::new(DrmPlaneResDeleter(recorder.clone())),
            Box::new(DrmAtomicReqDeleter(recorder.clone())),
            Box::new(DrmPropertyBlobDeleter(recorder.clone())),
            Box::new(DrmPropertyDeleter(recorder.clone())),
        ];
        for (index, deleter) in deleters.iter().enumerate() {
            deleter.delete(DrmObject(index as u64));
        }
        assert_eq!(
            *recorder.calls.borrow(),
            vec![
                ("connector", 0),
                ("encoder", 1),
                ("object_properties", 2),
                ("plane_resources", 3),
                ("atomic_req", 4),
                ("property_blob", 5),
                ("property", 6),
            ]
        );
    }

    #[test]
    fn free_deleter_accepts_any_value() {
        FreeDeleter.delete(vec![1u8, 2, 3]);
        let ptr: ScopedDrmColorLutPtr = ScopedPtr::new(Some(DrmObject(9)), FreeDeleter);
        assert_eq!(ptr.get(), Some(&DrmObject(9)));
    }
}
