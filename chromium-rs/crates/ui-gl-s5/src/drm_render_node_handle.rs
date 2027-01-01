// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/common/drm_render_node_handle.h` and `.cc`: opens
//! a DRM render node and keeps its file descriptor.
//!
//! The C++ asks libdrm for the version of the device (`drmGetVersion`), and
//! stops the process if the answer is null. libdrm is not in the source tree
//! of a crate, so that call is the trait [`DrmVersionProbe`], which the caller
//! supplies. The file is opened without `O_CLOEXEC`, as in the C++, but the
//! standard library sets that flag on every file it opens.

use std::fs::OpenOptions;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::path::Path;

/// The one libdrm call of [`DrmRenderNodeHandle::initialize`].
pub trait DrmVersionProbe {
    /// `drmGetVersion(fd) != nullptr`: whether the device reports a version.
    fn has_version(&self, fd: RawFd) -> bool;
}

/// `ui::DrmRenderNodeHandle`: a DRM render node, opened for reading and
/// writing.
pub struct DrmRenderNodeHandle {
    drm_fd: Option<OwnedFd>,
    probe: Box<dyn DrmVersionProbe>,
}

impl DrmRenderNodeHandle {
    pub fn new(probe: Box<dyn DrmVersionProbe>) -> Self {
        DrmRenderNodeHandle {
            drm_fd: None,
            probe,
        }
    }

    /// Opens the device at `path`. Returns false if the file cannot be opened.
    ///
    /// # Panics
    ///
    /// Panics if the device does not report a version, as the `LOG(FATAL)` of
    /// C++ does.
    pub fn initialize(&mut self, path: &Path) -> bool {
        let drm_fd: OwnedFd = match OpenOptions::new().read(true).write(true).open(path) {
            Ok(file) => file.into(),
            Err(_) => return false,
        };
        if !self.probe.has_version(drm_fd.as_raw_fd()) {
            panic!("Can't get version for device: '{}'", path.display());
        }
        self.drm_fd = Some(drm_fd);
        true
    }

    /// Gives the file descriptor to the caller. The handle holds none after
    /// this, as the moved-from `ScopedFD` of C++ holds none.
    pub fn pass_fd(&mut self) -> Option<OwnedFd> {
        self.drm_fd.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Probe {
        answer: bool,
        asked: Rc<Cell<Option<RawFd>>>,
    }

    impl DrmVersionProbe for Probe {
        fn has_version(&self, fd: RawFd) -> bool {
            self.asked.set(Some(fd));
            self.answer
        }
    }

    #[test]
    fn missing_file_is_not_opened() {
        let asked = Rc::new(Cell::new(None));
        let mut handle = DrmRenderNodeHandle::new(Box::new(Probe {
            answer: true,
            asked: asked.clone(),
        }));
        assert!(!handle.initialize(Path::new("/nonexistent/render-node")));
        assert!(handle.pass_fd().is_none());
        assert_eq!(None, asked.get());
    }

    #[test]
    fn opens_and_passes_the_descriptor() {
        let dir = std::env::temp_dir().join("ui-gl-s5-drm-render-node-test");
        let _ = std::fs::create_dir_all(&dir);
        let node = dir.join("renderD128");
        assert!(std::fs::write(&node, b"").is_ok());

        let asked = Rc::new(Cell::new(None));
        let mut handle = DrmRenderNodeHandle::new(Box::new(Probe {
            answer: true,
            asked: asked.clone(),
        }));
        assert!(handle.initialize(&node));
        let fd = handle.pass_fd();
        let fd = fd.expect("a descriptor is kept");
        assert_eq!(Some(fd.as_raw_fd()), asked.get());
        assert!(handle.pass_fd().is_none());
        let _ = std::fs::remove_file(&node);
    }

    #[test]
    #[should_panic(expected = "Can't get version")]
    fn device_without_version_is_fatal() {
        let dir = std::env::temp_dir().join("ui-gl-s5-drm-render-node-fatal");
        let _ = std::fs::create_dir_all(&dir);
        let node = dir.join("renderD129");
        assert!(std::fs::write(&node, b"").is_ok());
        let mut handle = DrmRenderNodeHandle::new(Box::new(Probe {
            answer: false,
            asked: Rc::new(Cell::new(None)),
        }));
        let _ = handle.initialize(&node);
    }
}
