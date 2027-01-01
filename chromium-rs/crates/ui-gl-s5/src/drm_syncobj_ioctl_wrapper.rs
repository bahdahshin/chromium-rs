// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/host/drm_syncobj_ioctl_wrapper.h` and `.cc`:
//! the DRM synchronization object calls, made on one device file.
//!
//! The C++ forwards each call to libdrm (`drmSyncobjCreate` and so on). libdrm
//! is not in the source tree of a crate, so those calls are the trait
//! [`DrmSyncobjIoctl`], which the caller supplies. Each method returns the
//! value that the libdrm function returns, with the same out parameters.

use std::os::fd::{AsRawFd, OwnedFd, RawFd};

/// The libdrm calls of the synchronization objects. `fd` is the device file
/// that [`DrmSyncobjIoctlWrapper`] holds.
pub trait DrmSyncobjIoctl {
    fn syncobj_create(&self, fd: RawFd, flags: u32, handle: &mut u32) -> i32;
    fn syncobj_destroy(&self, fd: RawFd, handle: u32) -> i32;
    fn syncobj_transfer(
        &self,
        fd: RawFd,
        dst_handle: u32,
        dst_point: u64,
        src_handle: u32,
        src_point: u64,
        flags: u32,
    ) -> i32;
    fn syncobj_handle_to_fd(&self, fd: RawFd, handle: u32, obj_fd: &mut i32) -> i32;
    fn syncobj_import_sync_file(&self, fd: RawFd, handle: u32, sync_file_fd: i32) -> i32;
    fn syncobj_export_sync_file(&self, fd: RawFd, handle: u32, sync_file_fd: &mut i32) -> i32;
    fn syncobj_eventfd(&self, fd: RawFd, handle: u32, point: u64, ev_fd: i32, flags: u32) -> i32;
}

/// `ui::DrmSyncobjIoctlWrapper`: owns the device file and forwards each call
/// to the libdrm calls of `ioctl`.
pub struct DrmSyncobjIoctlWrapper {
    fd: OwnedFd,
    ioctl: Box<dyn DrmSyncobjIoctl>,
}

impl DrmSyncobjIoctlWrapper {
    pub fn new(fd: OwnedFd, ioctl: Box<dyn DrmSyncobjIoctl>) -> Self {
        DrmSyncobjIoctlWrapper { fd, ioctl }
    }

    fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    pub fn syncobj_create(&self, flags: u32, handle: &mut u32) -> i32 {
        self.ioctl.syncobj_create(self.raw_fd(), flags, handle)
    }

    pub fn syncobj_destroy(&self, handle: u32) -> i32 {
        self.ioctl.syncobj_destroy(self.raw_fd(), handle)
    }

    pub fn syncobj_transfer(
        &self,
        dst_handle: u32,
        dst_point: u64,
        src_handle: u32,
        src_point: u64,
        flags: u32,
    ) -> i32 {
        self.ioctl.syncobj_transfer(
            self.raw_fd(),
            dst_handle,
            dst_point,
            src_handle,
            src_point,
            flags,
        )
    }

    pub fn syncobj_handle_to_fd(&self, handle: u32, obj_fd: &mut i32) -> i32 {
        self.ioctl
            .syncobj_handle_to_fd(self.raw_fd(), handle, obj_fd)
    }

    pub fn syncobj_import_sync_file(&self, handle: u32, sync_file_fd: i32) -> i32 {
        self.ioctl
            .syncobj_import_sync_file(self.raw_fd(), handle, sync_file_fd)
    }

    pub fn syncobj_export_sync_file(&self, handle: u32, sync_file_fd: &mut i32) -> i32 {
        self.ioctl
            .syncobj_export_sync_file(self.raw_fd(), handle, sync_file_fd)
    }

    pub fn syncobj_eventfd(&self, handle: u32, point: u64, ev_fd: i32, flags: u32) -> i32 {
        self.ioctl
            .syncobj_eventfd(self.raw_fd(), handle, point, ev_fd, flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs::File;

    #[derive(Default)]
    struct RecordingIoctl {
        calls: RefCell<Vec<(RawFd, String)>>,
    }

    impl DrmSyncobjIoctl for RecordingIoctl {
        fn syncobj_create(&self, fd: RawFd, flags: u32, handle: &mut u32) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("create {flags}")));
            *handle = 42;
            0
        }
        fn syncobj_destroy(&self, fd: RawFd, handle: u32) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("destroy {handle}")));
            -1
        }
        fn syncobj_transfer(
            &self,
            fd: RawFd,
            dst_handle: u32,
            dst_point: u64,
            src_handle: u32,
            src_point: u64,
            flags: u32,
        ) -> i32 {
            self.calls.borrow_mut().push((
                fd,
                format!("transfer {dst_handle} {dst_point} {src_handle} {src_point} {flags}"),
            ));
            0
        }
        fn syncobj_handle_to_fd(&self, fd: RawFd, handle: u32, obj_fd: &mut i32) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("to_fd {handle}")));
            *obj_fd = 9;
            0
        }
        fn syncobj_import_sync_file(&self, fd: RawFd, handle: u32, sync_file_fd: i32) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("import {handle} {sync_file_fd}")));
            0
        }
        fn syncobj_export_sync_file(&self, fd: RawFd, handle: u32, sync_file_fd: &mut i32) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("export {handle}")));
            *sync_file_fd = 10;
            0
        }
        fn syncobj_eventfd(
            &self,
            fd: RawFd,
            handle: u32,
            point: u64,
            ev_fd: i32,
            flags: u32,
        ) -> i32 {
            self.calls
                .borrow_mut()
                .push((fd, format!("eventfd {handle} {point} {ev_fd} {flags}")));
            0
        }
    }

    #[test]
    fn forwards_every_call_with_the_device_fd() {
        let file = File::open("/dev/null").expect("open /dev/null");
        let raw = file.as_raw_fd();
        let owned: OwnedFd = file.into();
        let calls = std::rc::Rc::new(RecordingIoctl::default());
        // The recorder is shared so that the test can read it after the call.
        struct Shared(std::rc::Rc<RecordingIoctl>);
        impl DrmSyncobjIoctl for Shared {
            fn syncobj_create(&self, fd: RawFd, flags: u32, handle: &mut u32) -> i32 {
                self.0.syncobj_create(fd, flags, handle)
            }
            fn syncobj_destroy(&self, fd: RawFd, handle: u32) -> i32 {
                self.0.syncobj_destroy(fd, handle)
            }
            fn syncobj_transfer(
                &self,
                fd: RawFd,
                dst_handle: u32,
                dst_point: u64,
                src_handle: u32,
                src_point: u64,
                flags: u32,
            ) -> i32 {
                self.0
                    .syncobj_transfer(fd, dst_handle, dst_point, src_handle, src_point, flags)
            }
            fn syncobj_handle_to_fd(&self, fd: RawFd, handle: u32, obj_fd: &mut i32) -> i32 {
                self.0.syncobj_handle_to_fd(fd, handle, obj_fd)
            }
            fn syncobj_import_sync_file(&self, fd: RawFd, handle: u32, s: i32) -> i32 {
                self.0.syncobj_import_sync_file(fd, handle, s)
            }
            fn syncobj_export_sync_file(&self, fd: RawFd, handle: u32, s: &mut i32) -> i32 {
                self.0.syncobj_export_sync_file(fd, handle, s)
            }
            fn syncobj_eventfd(&self, fd: RawFd, h: u32, p: u64, e: i32, f: u32) -> i32 {
                self.0.syncobj_eventfd(fd, h, p, e, f)
            }
        }
        let wrapper = DrmSyncobjIoctlWrapper::new(owned, Box::new(Shared(calls.clone())));

        let mut handle = 0;
        assert_eq!(0, wrapper.syncobj_create(3, &mut handle));
        assert_eq!(42, handle);
        assert_eq!(-1, wrapper.syncobj_destroy(42));
        assert_eq!(0, wrapper.syncobj_transfer(1, 2, 3, 4, 5));
        let mut obj_fd = 0;
        assert_eq!(0, wrapper.syncobj_handle_to_fd(7, &mut obj_fd));
        assert_eq!(9, obj_fd);
        assert_eq!(0, wrapper.syncobj_import_sync_file(8, 11));
        let mut sync_fd = 0;
        assert_eq!(0, wrapper.syncobj_export_sync_file(8, &mut sync_fd));
        assert_eq!(10, sync_fd);
        assert_eq!(0, wrapper.syncobj_eventfd(6, 5, 4, 2));

        let recorded = calls.calls.borrow();
        assert_eq!(7, recorded.len());
        assert!(recorded.iter().all(|(fd, _)| *fd == raw));
        assert_eq!("create 3", recorded[0].1);
        assert_eq!("transfer 1 2 3 4 5", recorded[2].1);
        assert_eq!("eventfd 6 5 4 2", recorded[6].1);
    }
}
