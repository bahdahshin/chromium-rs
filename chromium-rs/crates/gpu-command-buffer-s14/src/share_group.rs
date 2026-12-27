// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/client/share_group.{h,cc}.
//!
//! `GLES2Implementation` is not in any crate. The share group only needs a few
//! of its members, which are the trait [`ShareGroupGl`]. The delete and bind
//! functions that C++ takes as member pointers of `GLES2Implementation` are
//! plain function pointers over that type `G`.
//!
//! `ShareGroup` is not reference counted here. A caller that shares it uses
//! `Arc`, as the C++ callers use `RefCountedThreadSafe`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use gpu_command_buffer_client_6::program_info_manager::ProgramInfoManager;
use gpu_command_buffer_s3::gl2_types::{GLenum, GLintptr, GLsizei, GLsizeiptr, GLuint};
use gpu_command_buffer_s3::id_allocator::IdAllocator;
use gpu_command_buffer_s9::gpu::command_buffer::common::gles2_cmd_format::id_namespaces::{
    SharedIdNamespaces, NUM_RANGE_ID_NAMESPACES,
};

/// The number of shared id namespaces (`kNumSharedIdNamespaces`).
pub const NUM_SHARED_ID_NAMESPACES: usize = SharedIdNamespaces::NumSharedIdNamespaces as usize;

/// The number of range id namespaces (`id_namespaces::kNumRangeIdNamespaces`).
pub const NUM_RANGE_ID_NAMESPACE_COUNT: usize = NUM_RANGE_ID_NAMESPACES as usize;

/// The members of `GLES2Implementation` that the share group uses.
pub trait ShareGroupGl {
    /// `share_group_context_data()`: the per-context id data of this context.
    fn share_group_context_data(&mut self) -> &mut ShareGroupContextData;
    /// `helper()->flush_generation()`.
    fn helper_flush_generation(&self) -> u32;
    /// `helper()->CommandBufferHelper::OrderingBarrier()`.
    fn helper_ordering_barrier(&mut self);
}

/// Member pointers `DeleteFn` and `DeleteRangeFn` of `GLES2Implementation`.
pub type DeleteFn<G> = fn(&mut G, GLsizei, &[GLuint]);
pub type DeleteRangeFn<G> = fn(&mut G, GLuint, GLsizei);
/// Member pointers `BindFn`, `BindIndexedFn` and `BindIndexedRangeFn`.
pub type BindFn<G> = fn(&mut G, GLenum, GLuint);
pub type BindIndexedFn<G> = fn(&mut G, GLenum, GLuint, GLuint);
pub type BindIndexedRangeFn<G> = fn(&mut G, GLenum, GLuint, GLuint, GLintptr, GLsizeiptr);

/// State of the ids that are freed in one context of the share group.
#[derive(Debug, Default)]
pub struct IdHandlerData {
    pub freed_ids: Vec<GLuint>,
    pub flush_generation: u32,
}

/// `ShareGroupContextData`: the freed ids of each shared namespace, per context.
#[derive(Debug, Default)]
pub struct ShareGroupContextData {
    id_handler_data: [IdHandlerData; NUM_SHARED_ID_NAMESPACES],
}

impl ShareGroupContextData {
    pub fn id_handler_data(&mut self, namespace_id: SharedIdNamespaces) -> &mut IdHandlerData {
        // Every namespace is one of the enum values, which index the array.
        &mut self.id_handler_data[namespace_id as usize]
    }
}

/// Base class for id handlers.
pub trait IdHandlerInterface<G: ShareGroupGl + 'static>: Send + Sync {
    /// Generates some ids. The slice length is `n`.
    fn make_ids(&self, gl: &mut G, ids: &mut [GLuint]);
    /// Frees some ids. The slice length is `n`.
    fn free_ids(&self, gl: &mut G, ids: &[GLuint], delete_fn: DeleteFn<G>) -> bool;
    /// Marks an id as used for glBind functions. id = 0 does nothing.
    fn mark_as_used_for_bind(
        &self,
        gl: &mut G,
        target: GLenum,
        id: GLuint,
        bind_fn: BindFn<G>,
    ) -> bool;
    /// This is for glBindBufferBase.
    fn mark_as_used_for_bind_indexed(
        &self,
        gl: &mut G,
        target: GLenum,
        index: GLuint,
        id: GLuint,
        bind_fn: BindIndexedFn<G>,
    ) -> bool;
    /// This is for glBindBufferRange.
    #[allow(clippy::too_many_arguments)]
    fn mark_as_used_for_bind_indexed_range(
        &self,
        gl: &mut G,
        target: GLenum,
        index: GLuint,
        id: GLuint,
        offset: GLintptr,
        size: GLsizeiptr,
        bind_fn: BindIndexedRangeFn<G>,
    ) -> bool;
    /// Called when a context in the share group is destructed.
    fn free_context(&self, gl: &mut G);
}

/// Base class for range id handlers.
pub trait RangeIdHandlerInterface<G: ShareGroupGl + 'static>: Send + Sync {
    /// Makes a continuous range of `n` ids. Returns the first id, or 0 if the
    /// allocation failed.
    fn make_id_range(&self, gl: &mut G, n: GLsizei) -> GLuint;
    /// Frees a continuous `range` of ids beginning at `first_id`.
    fn free_id_range(
        &self,
        gl: &mut G,
        first_id: GLuint,
        range: GLsizei,
        delete_fn: DeleteRangeFn<G>,
    );
    /// Called when a context in the share group is destructed.
    fn free_context(&self, gl: &mut G);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The state of an id in `StrictIdHandler`.
const ID_FREE: u8 = 0;
const ID_PENDING_FREE: u8 = 1;
const ID_IN_USE: u8 = 2;

#[derive(Debug, Default)]
struct StrictIdState {
    id_states: Vec<u8>,
    free_ids: Vec<GLuint>,
}

/// An id handler that requires Gen before Bind.
#[derive(Debug)]
struct StrictIdHandler {
    id_namespace: SharedIdNamespaces,
    state: Mutex<StrictIdState>,
}

impl StrictIdHandler {
    fn new(id_namespace: SharedIdNamespaces) -> Self {
        StrictIdHandler {
            id_namespace,
            state: Mutex::new(StrictIdState::default()),
        }
    }

    /// Makes the ids that were freed in an earlier flush generation available.
    fn collect_pending_free_ids<G: ShareGroupGl>(&self, gl: &mut G, state: &mut StrictIdState) {
        let flush_generation = gl.helper_flush_generation();
        let ctxt_data = gl
            .share_group_context_data()
            .id_handler_data(self.id_namespace);
        if ctxt_data.flush_generation != flush_generation {
            ctxt_data.flush_generation = flush_generation;
            for id in ctxt_data.freed_ids.drain(..) {
                if let Some(index) = usize::try_from(id).ok().and_then(|id| id.checked_sub(1)) {
                    if let Some(slot) = state.id_states.get_mut(index) {
                        *slot = ID_FREE;
                    }
                }
                state.free_ids.push(id);
            }
        }
    }

    fn id_valid_for_bind(&self, id: GLuint) -> bool {
        if id == 0 {
            return true;
        }
        let state = lock(&self.state);
        index_of(id).and_then(|index| state.id_states.get(index)) == Some(&ID_IN_USE)
    }
}

/// The index of a 1-based id in `id_states`, or `None` for id 0.
fn index_of(id: GLuint) -> Option<usize> {
    usize::try_from(id).ok()?.checked_sub(1)
}

impl<G: ShareGroupGl + 'static> IdHandlerInterface<G> for StrictIdHandler {
    fn make_ids(&self, gl: &mut G, ids: &mut [GLuint]) {
        let mut state = lock(&self.state);
        // Collect pending FreeIds from other flush_generation.
        self.collect_pending_free_ids(gl, &mut state);
        for id in ids.iter_mut() {
            if let Some(freed) = state.free_ids.pop() {
                // Allocate a previously freed Id, and record kIdInUse state.
                *id = freed;
                if let Some(slot) = index_of(freed).and_then(|index| state.id_states.get_mut(index))
                {
                    debug_assert!(*slot == ID_FREE);
                    *slot = ID_IN_USE;
                }
            } else {
                // Allocate a new Id.
                state.id_states.push(ID_IN_USE);
                *id = state.id_states.len() as GLuint;
            }
        }
    }

    fn free_ids(&self, gl: &mut G, ids: &[GLuint], delete_fn: DeleteFn<G>) -> bool {
        // The delete stub must run before CollectPendingFreeIds.
        let n = ids.len() as GLsizei;
        delete_fn(gl, n, ids);
        let mut return_value = true;
        let mut state = lock(&self.state);
        // Collect pending FreeIds from other flush_generation.
        self.collect_pending_free_ids(gl, &mut state);
        // Save Ids to free in a later flush_generation.
        let max_valid_id = state.id_states.len() as GLuint;
        for &id in ids {
            if id == 0 {
                continue;
            }
            if id > max_valid_id {
                // Caller will generate an error.
                return_value = false;
                continue;
            }
            // Save freed Id for later.
            let slot = index_of(id).and_then(|index| state.id_states.get_mut(index));
            match slot {
                Some(slot) if *slot == ID_IN_USE => {
                    *slot = ID_PENDING_FREE;
                    gl.share_group_context_data()
                        .id_handler_data(self.id_namespace)
                        .freed_ids
                        .push(id);
                }
                _ => {
                    // Already freed.
                    return_value = false;
                }
            }
        }
        return_value
    }

    fn mark_as_used_for_bind(
        &self,
        gl: &mut G,
        target: GLenum,
        id: GLuint,
        bind_fn: BindFn<G>,
    ) -> bool {
        debug_assert!(self.id_valid_for_bind(id));
        bind_fn(gl, target, id);
        true
    }

    fn mark_as_used_for_bind_indexed(
        &self,
        gl: &mut G,
        target: GLenum,
        index: GLuint,
        id: GLuint,
        bind_fn: BindIndexedFn<G>,
    ) -> bool {
        debug_assert!(self.id_valid_for_bind(id));
        bind_fn(gl, target, index, id);
        true
    }

    fn mark_as_used_for_bind_indexed_range(
        &self,
        gl: &mut G,
        target: GLenum,
        index: GLuint,
        id: GLuint,
        offset: GLintptr,
        size: GLsizeiptr,
        bind_fn: BindIndexedRangeFn<G>,
    ) -> bool {
        debug_assert!(self.id_valid_for_bind(id));
        bind_fn(gl, target, index, id, offset, size);
        true
    }

    fn free_context(&self, gl: &mut G) {
        let mut state = lock(&self.state);
        self.collect_pending_free_ids(gl, &mut state);
    }
}

/// An id handler for ids that are never reused. Ids of this kind have no bind.
#[derive(Debug)]
struct NonReusedIdHandler {
    last_id: Mutex<GLuint>,
}

impl<G: ShareGroupGl + 'static> IdHandlerInterface<G> for NonReusedIdHandler {
    fn make_ids(&self, _gl: &mut G, ids: &mut [GLuint]) {
        let mut last_id = lock(&self.last_id);
        for id in ids.iter_mut() {
            *last_id = last_id.wrapping_add(1);
            *id = *last_id;
        }
    }

    fn free_ids(&self, gl: &mut G, ids: &[GLuint], delete_fn: DeleteFn<G>) -> bool {
        // Ids are never freed.
        delete_fn(gl, ids.len() as GLsizei, ids);
        true
    }

    // This is only used for Shaders and Programs, which have no bind.
    fn mark_as_used_for_bind(
        &self,
        _gl: &mut G,
        _target: GLenum,
        _id: GLuint,
        _bind_fn: BindFn<G>,
    ) -> bool {
        false
    }

    fn mark_as_used_for_bind_indexed(
        &self,
        _gl: &mut G,
        _target: GLenum,
        _index: GLuint,
        _id: GLuint,
        _bind_fn: BindIndexedFn<G>,
    ) -> bool {
        false
    }

    fn mark_as_used_for_bind_indexed_range(
        &self,
        _gl: &mut G,
        _target: GLenum,
        _index: GLuint,
        _id: GLuint,
        _offset: GLintptr,
        _size: GLsizeiptr,
        _bind_fn: BindIndexedRangeFn<G>,
    ) -> bool {
        false
    }

    fn free_context(&self, _gl: &mut G) {}
}

/// A range id handler: the ids of one range are contiguous.
#[derive(Debug)]
struct RangeIdHandler {
    id_allocator: Mutex<IdAllocator>,
}

impl<G: ShareGroupGl + 'static> RangeIdHandlerInterface<G> for RangeIdHandler {
    fn make_id_range(&self, _gl: &mut G, n: GLsizei) -> GLuint {
        let mut allocator = lock(&self.id_allocator);
        allocator.allocate_id_range(n as GLuint)
    }

    fn free_id_range(
        &self,
        gl: &mut G,
        first_id: GLuint,
        range: GLsizei,
        delete_fn: DeleteRangeFn<G>,
    ) {
        let mut allocator = lock(&self.id_allocator);
        debug_assert!(range > 0);
        allocator.free_id_range(first_id, range as GLuint);
        delete_fn(gl, first_id, range);
        gl.helper_ordering_barrier();
    }

    fn free_context(&self, _gl: &mut G) {}
}

/// `ShareGroup`: the resources that the contexts of one share group share.
pub struct ShareGroup<G: ShareGroupGl + 'static> {
    id_handlers: [Box<dyn IdHandlerInterface<G>>; NUM_SHARED_ID_NAMESPACES],
    range_id_handlers: Vec<Box<dyn RangeIdHandlerInterface<G>>>,
    program_info_manager: ProgramInfoManager,
    tracing_guid: u64,
    lost: AtomicBool,
}

impl<G: ShareGroupGl + 'static> ShareGroup<G> {
    pub fn new(tracing_guid: u64) -> Self {
        let id_handlers: [Box<dyn IdHandlerInterface<G>>; NUM_SHARED_ID_NAMESPACES] =
            std::array::from_fn(|i| {
                if i == SharedIdNamespaces::ProgramsAndShaders as usize {
                    Box::new(NonReusedIdHandler {
                        last_id: Mutex::new(0),
                    }) as Box<dyn IdHandlerInterface<G>>
                } else {
                    Box::new(StrictIdHandler::new(shared_namespace(i)))
                }
            });
        let range_id_handlers = (0..NUM_RANGE_ID_NAMESPACE_COUNT)
            .map(|_| {
                Box::new(RangeIdHandler {
                    id_allocator: Mutex::new(IdAllocator::new()),
                }) as Box<dyn RangeIdHandlerInterface<G>>
            })
            .collect();
        ShareGroup {
            id_handlers,
            range_id_handlers,
            program_info_manager: ProgramInfoManager::new(),
            tracing_guid,
            lost: AtomicBool::new(false),
        }
    }

    pub fn get_id_handler(&self, namespace_id: SharedIdNamespaces) -> &dyn IdHandlerInterface<G> {
        self.id_handlers[namespace_id as usize].as_ref()
    }

    /// Returns `None` for a range namespace that does not exist.
    pub fn get_range_id_handler(
        &self,
        range_namespace_id: i32,
    ) -> Option<&dyn RangeIdHandlerInterface<G>> {
        let index = usize::try_from(range_namespace_id).ok()?;
        self.range_id_handlers.get(index).map(Box::as_ref)
    }

    pub fn program_info_manager(&self) -> &ProgramInfoManager {
        &self.program_info_manager
    }

    /// `SetProgramInfoManagerForTesting`: installs a new program info manager.
    /// Used for testing only. The C++ replaces the pointer of a shared object;
    /// here the share group is owned exclusively when it is changed, so the
    /// replacement needs `&mut self`.
    pub fn set_program_info_manager_for_testing(&mut self, manager: ProgramInfoManager) {
        self.program_info_manager = manager;
    }

    pub fn free_context(&self, gl: &mut G) {
        for handler in &self.id_handlers {
            handler.free_context(gl);
        }
        for range_id_handler in &self.range_id_handlers {
            range_id_handler.free_context(gl);
        }
    }

    pub fn tracing_guid(&self) -> u64 {
        self.tracing_guid
    }

    /// Marks the share group as lost when an error occurs on any context in the
    /// group. Thread safe, as contexts may be on different threads.
    pub fn lose(&self) {
        self.lost.store(true, Ordering::SeqCst);
    }

    /// Whether any context in the share group has reported itself lost.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }
}

/// The shared namespace of an index of the handler array.
fn shared_namespace(index: usize) -> SharedIdNamespaces {
    match index {
        0 => SharedIdNamespaces::Buffers,
        1 => SharedIdNamespaces::ProgramsAndShaders,
        2 => SharedIdNamespaces::Renderbuffers,
        3 => SharedIdNamespaces::Textures,
        4 => SharedIdNamespaces::Samplers,
        _ => SharedIdNamespaces::Syncs,
    }
}

#[cfg(test)]
mod tests;
