// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/gpu_fence_manager.h` and `.cc`, in `gpu::gles2`.
//!
//! The manager keeps the GpuFence objects of one context, by client id. The GL
//! fences come from `ui-gl`: `GlFence` and `GlFenceEnvironment` stand for
//! `gl::GLFence` and the current GL state, which the caller supplies.

use chromium_base::feature::FeatureList;
use std::collections::BTreeMap;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gl_s3::gl_fence::{
    create_for_gpu_fence, create_from_gpu_fence_handle, GlFence, GlFenceEnvironment,
};

/// `GpuFenceManager::GpuFenceEntry`: a fence that was created in this context,
/// or one that was made from a handle. Only one of the two is set.
#[derive(Default)]
struct GpuFenceEntry {
    /// The handle of a fence that was created from one, which is made into a GL
    /// fence only when it is waited on.
    fence_handle: GpuFenceHandle,
    /// The GL fence of a fence that this context created.
    gl_fence: Option<Box<dyn GlFence>>,
}

/// `gpu::gles2::GpuFenceManager`: tracks GpuFence objects and their state. As
/// GpuFence objects are not shared, there is one GpuFenceManager per context.
///
/// Destroy must be called before the manager is dropped; the C++ destructor
/// checks this with a DCHECK, which is a debug assertion here.
#[derive(Default)]
pub struct GpuFenceManager {
    gpu_fence_entries: BTreeMap<u32, GpuFenceEntry>,
}

impl Drop for GpuFenceManager {
    fn drop(&mut self) {
        debug_assert!(self.gpu_fence_entries.is_empty());
    }
}

impl GpuFenceManager {
    /// `GpuFenceManager()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CreateGpuFence(client_id)`: makes a GL fence for `client_id`. Returns
    /// false if the id is already used.
    pub fn create_gpu_fence(&mut self, client_id: u32, env: &dyn GlFenceEnvironment) -> bool {
        self.create_gpu_fence_with(client_id, || Some(create_for_gpu_fence(env)))
    }

    /// `CreateGpuFence(client_id)` with the GL fence made by `make_fence`. A
    /// `None` from `make_fence` is the null that `GLFence::CreateForGpuFence()`
    /// returns, and then this returns false and keeps no entry. Returns false
    /// too if the id is already used. `make_fence` is not called in that case.
    pub fn create_gpu_fence_with(
        &mut self,
        client_id: u32,
        make_fence: impl FnOnce() -> Option<Box<dyn GlFence>>,
    ) -> bool {
        // This must be a new entry.
        if self.gpu_fence_entries.contains_key(&client_id) {
            return false;
        }
        let Some(gl_fence) = make_fence() else {
            return false;
        };
        let entry = GpuFenceEntry {
            fence_handle: GpuFenceHandle::default(),
            gl_fence: Some(gl_fence),
        };
        let previous = self.gpu_fence_entries.insert(client_id, entry);
        debug_assert!(previous.is_none());
        true
    }

    /// `CreateGpuFenceFromHandle(client_id, handle)`: keeps `handle` for
    /// `client_id`. Returns false if the handle is null or the id is used.
    pub fn create_gpu_fence_from_handle(&mut self, client_id: u32, handle: GpuFenceHandle) -> bool {
        // The handle must be valid. The fallback kEmpty type cannot be duplicated.
        if handle.is_null() {
            return false;
        }
        // This must be a new entry.
        if self.gpu_fence_entries.contains_key(&client_id) {
            return false;
        }
        let entry = GpuFenceEntry {
            fence_handle: handle,
            gl_fence: None,
        };
        let previous = self.gpu_fence_entries.insert(client_id, entry);
        debug_assert!(previous.is_none());
        true
    }

    /// `IsValidGpuFence(client_id)`.
    pub fn is_valid_gpu_fence(&self, client_id: u32) -> bool {
        self.gpu_fence_entries.contains_key(&client_id)
    }

    /// `GetGpuFence(client_id)`: a GpuFence that holds the fence. `None` if the
    /// id is not used.
    ///
    /// # Panics
    /// Debug builds: if an entry has both or neither of a handle and a GL fence.
    pub fn get_gpu_fence(&self, client_id: u32, features: &FeatureList) -> Option<GpuFence> {
        let entry = self.gpu_fence_entries.get(&client_id)?;
        debug_assert!(entry.gl_fence.is_some() || !entry.fence_handle.is_null());
        debug_assert!(entry.gl_fence.is_none() || entry.fence_handle.is_null());
        if !entry.fence_handle.is_null() {
            return Some(GpuFence::new(entry.fence_handle.clone_handle(features)));
        }
        entry
            .gl_fence
            .as_ref()
            .and_then(|fence| fence.get_gpu_fence())
    }

    /// `GpuFenceServerWait(client_id)`: waits for the fence on the GPU. Returns
    /// false if the id is not used.
    ///
    /// # Panics
    /// Debug builds: if an entry has both or neither of a handle and a GL fence.
    pub fn gpu_fence_server_wait(
        &self,
        client_id: u32,
        env: &dyn GlFenceEnvironment,
        features: &FeatureList,
    ) -> bool {
        self.gpu_fence_server_wait_with(
            client_id,
            |handle| Some(create_from_gpu_fence_handle(env, handle)),
            features,
        )
    }

    /// `GpuFenceServerWait(client_id)` with the GL fence for a handle made by
    /// `make_fence`. A `None` from `make_fence` is the null that
    /// `GLFence::CreateFromGpuFenceHandle()` returns, and then this returns
    /// false. A fence made in this context does not use `make_fence`.
    ///
    /// # Panics
    /// Debug builds: if an entry has both or neither of a handle and a GL fence.
    pub fn gpu_fence_server_wait_with(
        &self,
        client_id: u32,
        make_fence: impl FnOnce(GpuFenceHandle) -> Option<Box<dyn GlFence>>,
        features: &FeatureList,
    ) -> bool {
        let Some(entry) = self.gpu_fence_entries.get(&client_id) else {
            return false;
        };
        debug_assert!(entry.gl_fence.is_some() || !entry.fence_handle.is_null());
        debug_assert!(entry.gl_fence.is_none() || entry.fence_handle.is_null());
        if !entry.fence_handle.is_null() {
            let Some(gl_fence) = make_fence(entry.fence_handle.clone_handle(features)) else {
                return false;
            };
            gl_fence.server_wait();
            return true;
        }
        match entry.gl_fence.as_ref() {
            Some(gl_fence) => {
                gl_fence.server_wait();
                true
            }
            None => false,
        }
    }

    /// `RemoveGpuFence(client_id)`: forgets the fence. Returns false if the id
    /// was not used.
    pub fn remove_gpu_fence(&mut self, client_id: u32) -> bool {
        self.gpu_fence_entries.remove(&client_id).is_some()
    }

    /// `Destroy(have_context)`: forgets all fences. Without the context, the GL
    /// fences are invalidated first. Fences made from handles have no GL fence,
    /// so they are only dropped.
    pub fn destroy(&mut self, have_context: bool) {
        if !have_context {
            // Invalidate fences on context loss. This is a no-op for EGL fences,
            // but other platforms may want this.
            for entry in self.gpu_fence_entries.values() {
                if let Some(gl_fence) = entry.gl_fence.as_ref() {
                    gl_fence.invalidate();
                }
            }
        }
        self.gpu_fence_entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs::File;
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::rc::Rc;
    use ui_gfx_s1::gpu_fence_handle::USE_SMART_REF_FOR_GPU_FENCE_HANDLE;
    use ui_gl_s3::gl_display_egl_api::EglDisplayApi;

    /// What the fakes did.
    #[derive(Default)]
    struct Log {
        created: usize,
        server_waits: usize,
        invalidated: usize,
        destroyed: usize,
    }

    /// A GL fence that records its calls in the shared log. Its descriptor is
    /// given once, like the single `DupNativeFenceFDANDROID` of the C++ tests.
    struct FakeFence {
        log: Rc<RefCell<Log>>,
        fd: RefCell<Option<OwnedFd>>,
    }

    impl GlFence for FakeFence {
        fn has_completed(&self) -> bool {
            false
        }
        fn client_wait(&self) {}
        fn server_wait(&self) {
            self.log.borrow_mut().server_waits += 1;
        }
        fn invalidate(&self) {
            self.log.borrow_mut().invalidated += 1;
        }
        fn get_gpu_fence_handle(&self) -> GpuFenceHandle {
            let mut handle = GpuFenceHandle::default();
            if let Some(fd) = self.fd.borrow_mut().take() {
                handle.adopt(fd);
            }
            handle
        }
    }

    impl Drop for FakeFence {
        fn drop(&mut self) {
            self.log.borrow_mut().destroyed += 1;
        }
    }

    /// The GL state of the tests: every fence is a `FakeFence`.
    struct FakeEnv {
        log: Rc<RefCell<Log>>,
        /// The descriptor that the next fence made here will hand out.
        next_fd: RefCell<Option<OwnedFd>>,
    }

    impl FakeEnv {
        fn fence(&self) -> Box<dyn GlFence> {
            self.log.borrow_mut().created += 1;
            Box::new(FakeFence {
                log: Rc::clone(&self.log),
                fd: RefCell::new(self.next_fd.borrow_mut().take()),
            })
        }
    }

    impl GlFenceEnvironment for FakeEnv {
        fn gl_version_is_es3(&self) -> bool {
            true
        }
        fn driver_has_nv_fence(&self) -> bool {
            false
        }
        fn display_for_current_context(&self) -> Option<Rc<dyn EglDisplayApi>> {
            None
        }
        fn default_display(&self) -> Option<Rc<dyn EglDisplayApi>> {
            None
        }
        fn new_arb_fence(&self) -> Box<dyn GlFence> {
            self.fence()
        }
        fn new_egl_fence(&self) -> Option<Box<dyn GlFence>> {
            Some(self.fence())
        }
        fn new_nv_fence(&self) -> Box<dyn GlFence> {
            self.fence()
        }
        fn new_native_fence_from_handle(&self, _handle: GpuFenceHandle) -> Box<dyn GlFence> {
            Box::new(FakeFence {
                log: Rc::clone(&self.log),
                fd: RefCell::new(None),
            })
        }
        fn new_native_fence_for_gpu_fence(&self) -> Box<dyn GlFence> {
            self.fence()
        }
    }

    fn new_env() -> (FakeEnv, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        let env = FakeEnv {
            log: Rc::clone(&log),
            next_fd: RefCell::new(None),
        };
        (env, log)
    }

    fn dev_null() -> OwnedFd {
        OwnedFd::from(File::open("/dev/null").expect("open /dev/null"))
    }

    fn handle_from_dev_null() -> GpuFenceHandle {
        let mut handle = GpuFenceHandle::default();
        handle.adopt(dev_null());
        handle
    }

    /// A feature list with the smart reference feature of GpuFenceHandle on,
    /// as the tests of the C++ need.
    fn smart_ref_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&USE_SMART_REF_FOR_GPU_FENCE_HANDLE, true);
        features
    }

    #[test]
    fn basic() {
        let (env, log) = new_env();
        let features = FeatureList::default();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        const CLIENT2_ID: u32 = 2;

        // Sanity check that our client IDs are invalid at start.
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
        assert!(!manager.is_valid_gpu_fence(CLIENT2_ID));

        // Creating a new fence creates an underlying native sync object.
        assert!(manager.create_gpu_fence(CLIENT1_ID, &env));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));
        assert_eq!(log.borrow().created, 1);

        // Try a server wait on it.
        assert!(manager.gpu_fence_server_wait(CLIENT1_ID, &env, &features));
        assert_eq!(log.borrow().server_waits, 1);

        // Removing the fence marks it invalid, and destroys the sync object.
        assert!(manager.remove_gpu_fence(CLIENT1_ID));
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
        assert_eq!(log.borrow().destroyed, 1);

        // Removing a non-existent fence does not crash.
        assert!(!manager.remove_gpu_fence(CLIENT2_ID));
    }

    #[test]
    fn destruction() {
        let (env, log) = new_env();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
        assert!(manager.create_gpu_fence(CLIENT1_ID, &env));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));

        // Destroying the manager destroys any pending sync objects.
        manager.destroy(true);
        assert_eq!(log.borrow().destroyed, 1);
        assert_eq!(log.borrow().invalidated, 0);
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
    }

    #[test]
    fn get_gpu_fence() {
        let (env, log) = new_env();
        let features = FeatureList::default();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        let fd = dev_null();
        let fd_number = fd.as_raw_fd();
        *env.next_fd.borrow_mut() = Some(fd);
        assert!(manager.create_gpu_fence(CLIENT1_ID, &env));

        // The GpuFence holds the descriptor of the fence.
        let gpu_fence = manager.get_gpu_fence(CLIENT1_ID, &features);
        assert!(gpu_fence.is_some());
        let handle = gpu_fence
            .as_ref()
            .map(|fence| fence.get_gpu_fence_handle().peek());
        assert_eq!(handle, Some(Some(fd_number)));
        assert!(manager.get_gpu_fence(CLIENT1_ID + 1, &features).is_none());

        // Removing the fence marks it invalid.
        assert!(manager.remove_gpu_fence(CLIENT1_ID));
        assert_eq!(log.borrow().destroyed, 1);
    }

    #[test]
    fn duplication() {
        let (env, log) = new_env();
        let features = FeatureList::default();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));

        // Create a duplicate fence object from the handle.
        assert!(manager.create_gpu_fence_from_handle(CLIENT1_ID, handle_from_dev_null()));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));

        // Try a server wait on it.
        assert!(manager.gpu_fence_server_wait(CLIENT1_ID, &env, &features));
        assert_eq!(log.borrow().server_waits, 1);

        // Cleanup.
        assert!(manager.remove_gpu_fence(CLIENT1_ID));
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
    }

    #[test]
    fn smart_handle_implementation() {
        let (env, _log) = new_env();
        let features = smart_ref_features();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        let fd = dev_null();
        let fd_number = fd.as_raw_fd();
        *env.next_fd.borrow_mut() = Some(fd);

        // Creating a new fence creates an underlying native sync object.
        assert!(manager.create_gpu_fence(CLIENT1_ID, &env));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));

        // Get a GpuFence and its GpuFenceHandle. The descriptor is handed out
        // once, and the GpuFence closes it when it is dropped.
        let handle = {
            let gpu_fence = manager.get_gpu_fence(CLIENT1_ID, &features);
            assert!(gpu_fence.is_some());
            gpu_fence.map(|fence| fence.get_gpu_fence_handle().clone_handle(&features))
        };
        let mut handle = handle.unwrap_or_default();
        assert_eq!(handle.peek(), Some(fd_number));
        {
            let mut handle2 = handle.clone_handle(&features);
            assert_eq!(handle2.peek(), Some(fd_number));
            let scoped_fence = handle2.release();
            // There are multiple references to the same underlying fence, so
            // Release gives a different descriptor, a dup.
            assert!(scoped_fence.is_some_and(|fd| fd.as_raw_fd() != fd_number));
        }
        assert_eq!(handle.peek(), Some(fd_number));
        handle.reset();
        // The fixture's TearDown calls Destroy(false).
        manager.destroy(false);
    }

    #[test]
    fn smart_handle_optimization() {
        let (env, _log) = new_env();
        let features = smart_ref_features();
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        let fd = dev_null();
        let fd_number = fd.as_raw_fd();
        *env.next_fd.borrow_mut() = Some(fd);

        assert!(manager.create_gpu_fence(CLIENT1_ID, &env));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));

        let handle = {
            let gpu_fence = manager.get_gpu_fence(CLIENT1_ID, &features);
            gpu_fence.map(|fence| fence.get_gpu_fence_handle().clone_handle(&features))
        };
        let mut handle = handle.unwrap_or_default();
        assert_eq!(handle.peek(), Some(fd_number));

        let mut handle2 = handle.clone_handle(&features);
        assert_eq!(handle2.peek(), Some(fd_number));

        // Drop the reference in the original handle.
        handle.reset();
        assert!(handle.is_null());
        assert_eq!(handle.peek(), None);

        // Releasing the only reference gives back the original descriptor.
        let scoped_fence = handle2.release();
        assert_eq!(scoped_fence.map(|fd| fd.as_raw_fd()), Some(fd_number));
        // The fixture's TearDown calls Destroy(false).
        manager.destroy(false);
    }

    /// `CreateGpuFence` returns false when `GLFence::CreateForGpuFence()` gives
    /// null, and keeps no entry. An id that is in use is refused before any
    /// fence is made.
    #[test]
    fn create_with_null_gl_fence_fails() {
        let mut manager = GpuFenceManager::new();
        assert!(!manager.create_gpu_fence_with(1, || None));
        assert!(!manager.is_valid_gpu_fence(1));

        let (env, _log) = new_env();
        assert!(manager.create_gpu_fence(1, &env));
        let mut made = false;
        assert!(!manager.create_gpu_fence_with(1, || {
            made = true;
            None
        }));
        assert!(!made);
        assert!(manager.remove_gpu_fence(1));
    }

    /// `GpuFenceServerWait` returns false when `GLFence::CreateFromGpuFenceHandle()`
    /// gives null. The entry stays, as the C++ leaves it in the map.
    #[test]
    fn server_wait_with_null_gl_fence_fails() {
        let mut manager = GpuFenceManager::new();
        let features = FeatureList::default();
        assert!(manager.create_gpu_fence_from_handle(1, handle_from_dev_null()));
        assert!(!manager.gpu_fence_server_wait_with(1, |_handle| None, &features));
        assert!(manager.is_valid_gpu_fence(1));
        // An id that is not used is false, and the closure is not called.
        assert!(!manager.gpu_fence_server_wait_with(2, |_handle| None, &features));
        manager.destroy(false);
    }

    #[test]
    fn create_from_null_handle_fails() {
        let mut manager = GpuFenceManager::new();
        assert!(!manager.create_gpu_fence_from_handle(1, GpuFenceHandle::default()));
        assert!(!manager.is_valid_gpu_fence(1));
    }

    #[test]
    fn create_twice_fails() {
        let (env, _log) = new_env();
        let mut manager = GpuFenceManager::new();
        assert!(manager.create_gpu_fence(1, &env));
        assert!(!manager.create_gpu_fence(1, &env));
        assert!(!manager.create_gpu_fence_from_handle(1, handle_from_dev_null()));
        assert!(manager.remove_gpu_fence(1));
    }

    /// Entries created from a handle have no GL fence. Destroy without the
    /// context must not use a missing GL fence. There is deliberately no
    /// `remove_gpu_fence` call here.
    #[test]
    fn destroy_without_context_after_create_from_handle() {
        let mut manager = GpuFenceManager::new();
        const CLIENT1_ID: u32 = 1;
        assert!(manager.create_gpu_fence_from_handle(CLIENT1_ID, handle_from_dev_null()));
        assert!(manager.is_valid_gpu_fence(CLIENT1_ID));
        manager.destroy(false);
        assert!(!manager.is_valid_gpu_fence(CLIENT1_ID));
    }

    #[test]
    fn destroy_without_context_invalidates_gl_fences() {
        let (env, log) = new_env();
        let mut manager = GpuFenceManager::new();
        assert!(manager.create_gpu_fence(1, &env));
        manager.destroy(false);
        assert_eq!(log.borrow().invalidated, 1);
        assert_eq!(log.borrow().destroyed, 1);
    }
}
