// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/stable/native_pixmap_handle_mojom_traits.h` and
//! `.cc`: the conversion of a `gfx::NativePixmapPlane` and a
//! `gfx::NativePixmapHandle` to and from their mojom data views.
//!
//! The C++ `mojo::PlatformHandle` is the file descriptor itself here, as an
//! [`OwnedFd`], since the crate has no `PlatformHandle` type. A handle that
//! is not a valid file descriptor is `None`. The mojom data views are the
//! [`NativePixmapPlaneDataView`] and [`NativePixmapHandleDataView`] traits,
//! which the caller implements for its message.
//!
//! The `static_assert`s of the C++ that compare the field types are checked by
//! the Rust types.

use std::os::fd::OwnedFd;

use ui_gfx_s2::native_pixmap_handle::{NativePixmapHandle, NativePixmapPlane};

/// The mojom `NativePixmapPlaneDataView` of a plane, as the traits read it.
pub trait NativePixmapPlaneDataView {
    fn stride(&self) -> u32;
    fn offset(&self) -> u64;
    fn size(&self) -> u64;
    /// `TakeBufferHandle()`, as the file descriptor. `None` if the handle is
    /// not a valid file descriptor.
    fn take_buffer_handle(&mut self) -> Option<OwnedFd>;
}

/// The mojom `NativePixmapHandleDataView` of a pixmap handle, as the traits read
/// it.
pub trait NativePixmapHandleDataView {
    fn modifier(&self) -> u64;
    /// `ReadPlanes(&out->planes)`: fills `planes`. Returns false if the planes
    /// cannot be read.
    fn read_planes(&mut self, planes: &mut Vec<NativePixmapPlane>) -> bool;
}

/// `StructTraits<NativePixmapPlaneDataView, gfx::NativePixmapPlane>::stride`.
pub fn plane_stride(plane: &NativePixmapPlane) -> u32 {
    plane.stride
}

/// `StructTraits<NativePixmapPlaneDataView, gfx::NativePixmapPlane>::offset`.
pub fn plane_offset(plane: &NativePixmapPlane) -> u64 {
    plane.offset
}

/// `StructTraits<NativePixmapPlaneDataView, gfx::NativePixmapPlane>::size`.
pub fn plane_size(plane: &NativePixmapPlane) -> u64 {
    plane.size
}

/// `StructTraits<NativePixmapPlaneDataView, gfx::NativePixmapPlane>::buffer_handle`.
/// It takes the file descriptor out of the plane.
///
/// # Panics
///
/// Panics if the plane has no valid file descriptor, as the C++ `CHECK` does.
pub fn plane_buffer_handle(plane: &mut NativePixmapPlane) -> OwnedFd {
    let Some(fd) = plane.fd.take() else {
        panic!("CHECK failed: plane.fd.is_valid()");
    };
    fd
}

/// `StructTraits<NativePixmapPlaneDataView, gfx::NativePixmapPlane>::Read`.
/// Returns false if the buffer handle is not a file descriptor. The stride,
/// offset and size are set before that check, as in the C++.
pub fn read_plane<D: NativePixmapPlaneDataView>(data: &mut D, out: &mut NativePixmapPlane) -> bool {
    out.stride = data.stride();
    out.offset = data.offset();
    out.size = data.size();
    match data.take_buffer_handle() {
        Some(fd) => {
            out.fd = Some(fd);
            true
        }
        None => false,
    }
}

/// `StructTraits<NativePixmapHandleDataView, gfx::NativePixmapHandle>::planes`.
pub fn handle_planes(pixmap_handle: &mut NativePixmapHandle) -> &mut Vec<NativePixmapPlane> {
    &mut pixmap_handle.planes
}

/// `StructTraits<NativePixmapHandleDataView, gfx::NativePixmapHandle>::modifier`.
pub fn handle_modifier(pixmap_handle: &NativePixmapHandle) -> u64 {
    pixmap_handle.modifier
}

/// `StructTraits<NativePixmapHandleDataView, gfx::NativePixmapHandle>::Read`.
/// The C++ does not set `supports_zero_copy_webgpu_import`, so it is not set here.
pub fn read_handle<D: NativePixmapHandleDataView>(
    data: &mut D,
    out: &mut NativePixmapHandle,
) -> bool {
    out.modifier = data.modifier();
    data.read_planes(&mut out.planes)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixStream;

    use super::*;

    /// A data view that holds the values of a plane.
    struct FakePlaneView {
        stride: u32,
        offset: u64,
        size: u64,
        handle: Option<OwnedFd>,
    }

    impl NativePixmapPlaneDataView for FakePlaneView {
        fn stride(&self) -> u32 {
            self.stride
        }
        fn offset(&self) -> u64 {
            self.offset
        }
        fn size(&self) -> u64 {
            self.size
        }
        fn take_buffer_handle(&mut self) -> Option<OwnedFd> {
            self.handle.take()
        }
    }

    /// A data view that holds a handle and its planes.
    struct FakeHandleView {
        modifier: u64,
        planes: Option<Vec<NativePixmapPlane>>,
    }

    impl NativePixmapHandleDataView for FakeHandleView {
        fn modifier(&self) -> u64 {
            self.modifier
        }
        fn read_planes(&mut self, planes: &mut Vec<NativePixmapPlane>) -> bool {
            match self.planes.take() {
                Some(read) => {
                    *planes = read;
                    true
                }
                None => false,
            }
        }
    }

    fn socket_fd() -> OwnedFd {
        let (end, _peer) = UnixStream::pair().unwrap();
        OwnedFd::from(end)
    }

    #[test]
    fn plane_getters_return_fields() {
        let plane = NativePixmapPlane::new(50, 10, 2500, None);
        assert_eq!(plane_stride(&plane), 50);
        assert_eq!(plane_offset(&plane), 10);
        assert_eq!(plane_size(&plane), 2500);
    }

    #[test]
    fn plane_buffer_handle_takes_the_fd() {
        let mut plane = NativePixmapPlane::new(50, 0, 2500, Some(socket_fd()));
        let _fd = plane_buffer_handle(&mut plane);
        assert!(plane.fd.is_none());
    }

    #[test]
    #[should_panic]
    fn plane_buffer_handle_without_fd_panics() {
        let mut plane = NativePixmapPlane::new(50, 0, 2500, None);
        let _ = plane_buffer_handle(&mut plane);
    }

    #[test]
    fn read_plane_sets_fields_and_fd() {
        let mut view = FakePlaneView {
            stride: 50,
            offset: 0,
            size: 2500,
            handle: Some(socket_fd()),
        };
        let mut out = NativePixmapPlane::new(0, 0, 0, None);
        assert!(read_plane(&mut view, &mut out));
        assert_eq!(out.stride, 50);
        assert_eq!(out.offset, 0);
        assert_eq!(out.size, 2500);
        assert!(out.fd.is_some());
    }

    #[test]
    fn read_plane_without_fd_fails_after_setting_fields() {
        let mut view = FakePlaneView {
            stride: 25,
            offset: 2500,
            size: 625,
            handle: None,
        };
        let mut out = NativePixmapPlane::new(0, 0, 0, None);
        assert!(!read_plane(&mut view, &mut out));
        assert_eq!(out.stride, 25);
        assert_eq!(out.offset, 2500);
        assert_eq!(out.size, 625);
        assert!(out.fd.is_none());
    }

    #[test]
    fn read_handle_reads_modifier_and_planes() {
        let mut view = FakeHandleView {
            modifier: 123,
            planes: Some(vec![NativePixmapPlane::new(50, 0, 2500, Some(socket_fd()))]),
        };
        let mut out = NativePixmapHandle::default();
        assert!(read_handle(&mut view, &mut out));
        assert_eq!(out.modifier, 123);
        assert_eq!(out.planes.len(), 1);
        assert!(!out.supports_zero_copy_webgpu_import);
    }

    #[test]
    fn read_handle_fails_when_planes_cannot_be_read() {
        let mut view = FakeHandleView {
            modifier: 7,
            planes: None,
        };
        let mut out = NativePixmapHandle::default();
        assert!(!read_handle(&mut view, &mut out));
        assert_eq!(out.modifier, 7);
    }

    #[test]
    fn handle_planes_and_modifier_read_the_handle() {
        let mut handle = NativePixmapHandle {
            modifier: 5,
            ..NativePixmapHandle::default()
        };
        handle_planes(&mut handle).push(NativePixmapPlane::new(1, 2, 3, None));
        assert_eq!(handle_modifier(&handle), 5);
        assert_eq!(handle.planes.len(), 1);
    }

    /// The identity of the file of `fd`, as (device, inode). Two descriptors of
    /// one file have the same identity, as `kcmp(KCMP_FILE)` tells the C++ test.
    fn file_identity(fd: &OwnedFd) -> (u64, u64) {
        let file = File::from(fd.try_clone().unwrap());
        let metadata = file.metadata().unwrap();
        (metadata.dev(), metadata.ino())
    }

    /// The serialization of a plane, without a Mojo message: the fields are
    /// copied, and the file descriptor is moved out of the plane, as
    /// `buffer_handle` does. Panics without a valid descriptor, as the C++
    /// `CHECK` of the serialization does.
    fn serialize_plane(plane: &mut NativePixmapPlane) -> FakePlaneView {
        FakePlaneView {
            stride: plane.stride,
            offset: plane.offset,
            size: plane.size,
            handle: Some(plane_buffer_handle(plane)),
        }
    }

    #[test]
    fn valid_native_pixmap_plane() {
        let mut plane = NativePixmapPlane::new(50, 0, 2500, Some(socket_fd()));
        // The serialization moves the descriptor, so a duplicate is kept to
        // compare it with the descriptor that is read back.
        let duped_fd = plane.fd.as_ref().unwrap().try_clone().unwrap();

        let mut view = serialize_plane(&mut plane);
        let mut received = NativePixmapPlane::new(0, 0, 0, None);
        assert!(read_plane(&mut view, &mut received));

        assert_eq!(received.stride, 50);
        assert_eq!(received.offset, 0);
        assert_eq!(received.size, 2500);
        let received_fd = received.fd.as_ref().unwrap();
        assert_eq!(file_identity(&duped_fd), file_identity(received_fd));
    }

    #[test]
    #[should_panic]
    fn native_pixmap_plane_with_invalid_fd() {
        let mut plane = NativePixmapPlane::new(50, 0, 2500, None);
        let _view = serialize_plane(&mut plane);
    }

    #[test]
    fn valid_native_pixmap_handle() {
        let mut handle = NativePixmapHandle::default();
        handle
            .planes
            .push(NativePixmapPlane::new(50, 0, 2500, Some(socket_fd())));
        handle
            .planes
            .push(NativePixmapPlane::new(25, 2500, 625, Some(socket_fd())));
        handle.modifier = 123;
        handle.supports_zero_copy_webgpu_import = true;
        let duped_fds: Vec<OwnedFd> = handle
            .planes
            .iter()
            .map(|plane| plane.fd.as_ref().unwrap().try_clone().unwrap())
            .collect();

        // The serialization of the handle: the modifier, and each plane.
        let modifier = handle_modifier(&handle);
        let mut received_planes = Vec::new();
        for plane in handle.planes.iter_mut() {
            let mut view = serialize_plane(plane);
            let mut received = NativePixmapPlane::new(0, 0, 0, None);
            assert!(read_plane(&mut view, &mut received));
            received_planes.push(received);
        }
        let mut view = FakeHandleView {
            modifier,
            planes: Some(received_planes),
        };

        let mut received = NativePixmapHandle::default();
        assert!(read_handle(&mut view, &mut received));

        assert_eq!(received.planes.len(), duped_fds.len());
        let expected = [(50, 0, 2500), (25, 2500, 625)];
        for ((received_plane, duped_fd), (stride, offset, size)) in
            received.planes.iter().zip(&duped_fds).zip(expected)
        {
            assert_eq!(received_plane.stride, stride);
            assert_eq!(received_plane.offset, offset);
            assert_eq!(received_plane.size, size);
            let received_fd = received_plane.fd.as_ref().unwrap();
            assert_eq!(file_identity(duped_fd), file_identity(received_fd));
        }
        assert_eq!(received.modifier, 123);
        // The field is not intended to cross process boundaries, so it is false
        // by default.
        assert!(!received.supports_zero_copy_webgpu_import);
    }

    #[test]
    #[should_panic]
    fn native_pixmap_handle_with_invalid_fd() {
        let mut handle = NativePixmapHandle::default();
        handle
            .planes
            .push(NativePixmapPlane::new(50, 0, 2500, Some(socket_fd())));
        handle
            .planes
            .push(NativePixmapPlane::new(25, 2500, 625, None));
        handle.modifier = 123;
        for plane in handle.planes.iter_mut() {
            let _view = serialize_plane(plane);
        }
    }
}
