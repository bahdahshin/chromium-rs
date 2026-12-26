// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes of the interfaces that `ClientSharedImage` calls, for tests in this
//! crate and in the crates that use it. They are the Rust versions of
//! `gpu/command_buffer/client/test_shared_image_interface.{h,cc}` and of the
//! `viz` test fakes (`TestRasterInterface`, `TestGLES2Interface`,
//! `TestContextSupport`).
//!
//! The fakes that change state record their calls in one shared list, a
//! [`CallLog`], so that a test can check the order of the calls across the
//! interfaces. The fakes use `Cell` and `RefCell`, so they are used on one thread.
//!
//! Differences from the C++:
//! - [`TestSharedImageInterface::create_shared_image`] does not change the usage
//!   for the CPU use of a buffer (`GetCpuSIUsage` is not ported).
//! - The handles that the fakes make are shared memory handles without a
//!   region. A handle's region is needed only when the buffer is mapped, and the
//!   fake mappable buffers do not map it.
//! - Callbacks that the C++ fakes post to a task runner are kept in a list,
//!   and run by `run_posted_callbacks`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use components_viz_s1::shared_image_format::SharedImageFormat;
use components_viz_s1::shared_image_format_utils::shared_memory_row_size_for_shared_image_format;
use third_party_api::crypto::SecureRandom;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

use crate::client_shared_image::{ClientSharedImage, ExportedSharedImage};
use crate::gpu_memory_buffer_handle_info::GpuMemoryBufferHandleInfo;
use crate::interfaces::{
    BufferDescriptor, ContextSupport, GLES2Interface, InterfaceBase, MailboxFlags,
    MappableBufferFactory, OnceClosure, ReservedBuffer, ReservedTexture, SharedImageInterface,
    SharedImageInterfaceHolder, TextureDescriptor, WGPUBuffer, WGPUDevice, WGPUTexture,
    WebGPUInterface, WritableSharedMemoryMapping,
};
use crate::mailbox::Mailbox;
use crate::mappable_buffer::MappableBuffer;
use crate::shared_image_info::{SharedImageInfo, SharedImageMetadata};
use crate::shared_image_usage::SharedImageUsageSet;
use crate::sync_token::{CommandBufferId, SyncPointClientId, SyncToken};
use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;

/// The command buffer ID of the SharedImageInterface, which the fake uses for
/// the tokens that it generates.
const SHARED_IMAGE_INTERFACE_ROUTE: u64 = 1;

/// One call to a fake, as recorded in a [`CallLog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FakeCall {
    /// `WaitSyncTokenCHROMIUM`.
    WaitSyncToken(SyncToken),
    /// `CreateAndTexStorage2DSharedImageCHROMIUM`, with the texture it made.
    CreateAndTexStorage2D(Mailbox, u32),
    /// `BeginSharedImageAccessDirectCHROMIUM(texture, mode)`.
    BeginSharedImageAccessDirect(u32, u32),
    /// `EndSharedImageAccessDirectCHROMIUM(texture)`.
    EndSharedImageAccessDirect(u32),
    /// `DeleteTextures`.
    DeleteTextures(Vec<u32>),
    /// `CreateGpuFenceCHROMIUM`, with the fence it made.
    CreateGpuFence(u32),
    /// `DestroyGpuFenceCHROMIUM`.
    DestroyGpuFence(u32),
    /// `Flush`.
    Flush,
    /// `Finish`.
    Finish,
    /// `UpdateSharedImage`, with the token that it was given.
    UpdateSharedImage(SyncToken, Mailbox),
    /// `DestroySharedImage`, with the tokens it was given.
    DestroySharedImage(Vec<SyncToken>, Mailbox),
    /// `CopyToGpuMemoryBuffer`, with the tokens it was given.
    CopyToGpuMemoryBuffer(Vec<SyncToken>, Mailbox),
    /// `SignalSyncToken` of the SharedImageInterface.
    SignalSyncToken(Vec<SyncToken>),
    /// `VerifyFlush` of the SharedImageInterface.
    VerifyFlush,
    /// A call of a WebGPU fake, described in words.
    WebGpu(String),
}

/// The list that the fakes record their calls in, shared by them.
pub type CallLog = Rc<RefCell<Vec<FakeCall>>>;

/// A new, empty [`CallLog`].
pub fn new_call_log() -> CallLog {
    Rc::new(RefCell::new(Vec::new()))
}

/// A `SecureRandom` that counts. The bytes are different for each call, which
/// is what the mailboxes of the fakes need.
#[derive(Debug)]
pub struct CounterRandom(Cell<u64>);

impl CounterRandom {
    /// A source that starts from `seed`.
    pub fn new(seed: u64) -> Self {
        Self(Cell::new(seed))
    }
}

impl SecureRandom for CounterRandom {
    fn fill(&self, out: &mut [u8]) {
        let mut value = self.0.get();
        for byte in out.iter_mut() {
            value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut mixed = value;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            *byte = (mixed ^ (mixed >> 31)) as u8;
        }
        self.0.set(value);
    }
}

/// A mappable buffer of a fake. Its planes are zeroed memory.
pub struct TestMappableBuffer {
    gmb_type: GpuMemoryBufferType,
    strides: Vec<i32>,
    planes: Vec<Vec<u8>>,
    mapped: bool,
}

impl TestMappableBuffer {
    /// A buffer of `gmb_type`, with one plane for each plane of `format`.
    pub fn new(gmb_type: GpuMemoryBufferType, size: Size, format: SharedImageFormat) -> Self {
        let mut strides = Vec::new();
        let mut planes = Vec::new();
        for plane in 0..format.number_of_planes() {
            let row = shared_memory_row_size_for_shared_image_format(format, plane, size.width())
                .unwrap_or(0);
            let height = format.get_plane_size(plane, size).height();
            strides.push(i32::try_from(row).unwrap_or(i32::MAX));
            planes.push(vec![
                0;
                row.saturating_mul(usize::try_from(height).unwrap_or(0))
            ]);
        }
        Self {
            gmb_type,
            strides,
            planes,
            mapped: false,
        }
    }
}

impl MappableBuffer for TestMappableBuffer {
    fn map(&mut self) -> bool {
        self.mapped = true;
        true
    }

    fn map_async(&mut self, result_cb: Box<dyn FnOnce(bool)>) {
        let mapped = self.map();
        result_cb(mapped);
    }

    fn async_mapping_is_non_blocking(&self) -> bool {
        false
    }

    fn memory(&mut self, plane: usize) -> &mut [u8] {
        match self.planes.get_mut(plane) {
            Some(memory) => memory.as_mut_slice(),
            None => &mut [],
        }
    }

    fn unmap(&mut self) {
        self.mapped = false;
    }

    fn stride(&self, plane: usize) -> i32 {
        self.strides.get(plane).copied().unwrap_or(0)
    }

    fn get_type(&self) -> GpuMemoryBufferType {
        self.gmb_type
    }

    fn clone_handle(&self) -> GpuMemoryBufferHandle {
        let mut handle = GpuMemoryBufferHandle::default();
        handle.r#type = self.gmb_type;
        handle
    }
}

/// A `MappableBufferFactory` that makes [`TestMappableBuffer`]s.
#[derive(Clone, Copy, Debug, Default)]
pub struct TestMappableBufferFactory;

/// A shared memory handle of the given format and size, for the fakes. Its
/// region is empty, which the fake buffers do not need.
pub fn create_gmb_handle(format: SharedImageFormat, size: Size) -> GpuMemoryBufferHandle {
    let mut handle = GpuMemoryBufferHandle::default();
    handle.r#type = GpuMemoryBufferType::SharedMemoryBuffer;
    handle.offset = 0;
    handle.stride = u32::try_from(
        shared_memory_row_size_for_shared_image_format(format, 0, size.width()).unwrap_or(0),
    )
    .unwrap_or(0);
    handle
}

impl MappableBufferFactory for TestMappableBufferFactory {
    fn shared_memory_from_handle(
        &self,
        _handle: GpuMemoryBufferHandle,
        size: Size,
        format: SharedImageFormat,
    ) -> Option<Box<dyn MappableBuffer>> {
        Some(Box::new(TestMappableBuffer::new(
            GpuMemoryBufferType::SharedMemoryBuffer,
            size,
            format,
        )))
    }

    fn shared_memory_from_mapping(
        &self,
        _mapping: WritableSharedMemoryMapping,
        size: Size,
        format: SharedImageFormat,
    ) -> Option<Box<dyn MappableBuffer>> {
        Some(Box::new(TestMappableBuffer::new(
            GpuMemoryBufferType::SharedMemoryBuffer,
            size,
            format,
        )))
    }

    fn native_pixmap_from_handle(
        &self,
        _handle: GpuMemoryBufferHandle,
        size: Size,
        format: SharedImageFormat,
        _usage: BufferUsage,
    ) -> Option<Box<dyn MappableBuffer>> {
        Some(Box::new(TestMappableBuffer::new(
            GpuMemoryBufferType::NativePixmap,
            size,
            format,
        )))
    }

    fn allocate_for_testing(
        &self,
        _size: Size,
        _format: SharedImageFormat,
        _usage: BufferUsage,
    ) -> GpuMemoryBufferHandle {
        let mut handle = GpuMemoryBufferHandle::default();
        handle.r#type = GpuMemoryBufferType::SharedMemoryBuffer;
        handle
    }
}

/// The state of a [`TestSharedImageInterface`] that changes.
struct SharedImageInterfaceState {
    release_id: u64,
    shared_images: BTreeSet<Mailbox>,
    most_recent_size: Size,
    most_recent_generated_token: SyncToken,
    most_recent_destroy_tokens: Vec<SyncToken>,
    num_update_shared_image_no_fence_calls: usize,
    emulate_client_provided_native_buffer: bool,
    fail_shared_image_creation_with_buffer_usage: bool,
    posted_callbacks: Vec<OnceClosure>,
}

/// `gpu::TestSharedImageInterface`: a SharedImageInterface that keeps the
/// images in a set. It generates tokens and records what it is asked.
pub struct TestSharedImageInterface {
    holder: Rc<SharedImageInterfaceHolder>,
    features: FeatureList,
    log: CallLog,
    random: CounterRandom,
    factory: TestMappableBufferFactory,
    state: RefCell<SharedImageInterfaceState>,
}

impl TestSharedImageInterface {
    /// A new interface. The images it makes use `features`, and its calls go to
    /// `log`.
    pub fn new(features: FeatureList, log: CallLog) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let weak_interface: Weak<dyn SharedImageInterface> = weak.clone();
            Self {
                holder: Rc::new(SharedImageInterfaceHolder::from_weak(weak_interface)),
                features,
                log,
                random: CounterRandom::new(0x5eed),
                factory: TestMappableBufferFactory,
                state: RefCell::new(SharedImageInterfaceState {
                    release_id: 0,
                    shared_images: BTreeSet::new(),
                    most_recent_size: Size::default(),
                    most_recent_generated_token: SyncToken::default(),
                    most_recent_destroy_tokens: Vec::new(),
                    num_update_shared_image_no_fence_calls: 0,
                    emulate_client_provided_native_buffer: false,
                    fail_shared_image_creation_with_buffer_usage: false,
                    posted_callbacks: Vec::new(),
                }),
            }
        })
    }

    /// The holder of this interface, which the images of this interface use.
    pub fn holder(&self) -> Rc<SharedImageInterfaceHolder> {
        Rc::clone(&self.holder)
    }

    /// `CreateSharedImage(si_info, surface_handle)`: an image with no buffer.
    pub fn create_shared_image(&self, info: &SharedImageInfo) -> Rc<ClientSharedImage> {
        let sync_token = self.gen_unverified_sync_token();
        let mailbox = self.new_mailbox();
        let gmb_type = {
            let mut state = self.state.borrow_mut();
            state.shared_images.insert(mailbox);
            state.most_recent_size = info.size;
            if state.emulate_client_provided_native_buffer {
                GpuMemoryBufferType::NativePixmap
            } else {
                GpuMemoryBufferType::EmptyBuffer
            }
        };
        ClientSharedImage::new(
            mailbox,
            info,
            sync_token,
            self.holder(),
            gmb_type,
            self.features.clone(),
        )
    }

    /// `CreateSharedImage(si_info, surface_handle, buffer_usage, ...)`: an image
    /// with a new shared memory buffer. Returns `None` when the test asked for
    /// failures.
    pub fn create_shared_image_with_usage(
        &self,
        info: &SharedImageInfo,
        buffer_usage: BufferUsage,
    ) -> Option<Rc<ClientSharedImage>> {
        if self
            .state
            .borrow()
            .fail_shared_image_creation_with_buffer_usage
        {
            return None;
        }
        let handle = create_gmb_handle(info.format, info.size);
        Some(self.create_shared_image_with_handle(info, buffer_usage, handle))
    }

    /// `CreateSharedImage(si_info, surface_handle, buffer_usage, buffer_handle)`:
    /// an image backed by `buffer_handle`. A shared memory handle clears the
    /// external sampler, as the C++ does.
    pub fn create_shared_image_with_handle(
        &self,
        info: &SharedImageInfo,
        buffer_usage: BufferUsage,
        buffer_handle: GpuMemoryBufferHandle,
    ) -> Rc<ClientSharedImage> {
        let sync_token = self.gen_unverified_sync_token();
        let mailbox = self.new_mailbox();
        let mut info_copy = info.clone();
        if buffer_handle.r#type == GpuMemoryBufferType::SharedMemoryBuffer
            && info_copy.format.prefers_external_sampler()
        {
            info_copy.format.clear_prefers_external_sampler();
            if info_copy.alpha_type == third_party_api::skia::AlphaType::Premul {
                info_copy.alpha_type = third_party_api::skia::AlphaType::Unpremul;
            }
        }
        {
            let mut state = self.state.borrow_mut();
            state.shared_images.insert(mailbox);
            state.most_recent_size = info.size;
        }
        ClientSharedImage::from_handle_info(
            mailbox,
            &info_copy,
            sync_token,
            GpuMemoryBufferHandleInfo::new(buffer_handle, buffer_usage),
            self.holder(),
            &self.factory,
            self.features.clone(),
        )
    }

    /// `ImportSharedImage(exported)`: an image owned by this interface.
    pub fn import_shared_image(&self, exported: ExportedSharedImage) -> Rc<ClientSharedImage> {
        self.state
            .borrow_mut()
            .shared_images
            .insert(*exported.mailbox());
        ClientSharedImage::from_exported(
            exported,
            self.holder(),
            &self.factory,
            self.features.clone(),
        )
    }

    /// Makes a new mailbox, for an image that the interface creates.
    fn new_mailbox(&self) -> Mailbox {
        Mailbox::generate(&self.random)
    }

    /// `GenUnverifiedSyncToken`: the next token. Its release count goes up.
    pub fn gen_unverified_sync_token(&self) -> SyncToken {
        let mut state = self.state.borrow_mut();
        state.release_id += 1;
        let token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(SHARED_IMAGE_INTERFACE_ROUTE),
            state.release_id,
        );
        state.most_recent_generated_token = token;
        token
    }

    /// `GenVerifiedSyncToken`: the next token, verified.
    pub fn gen_verified_sync_token(&self) -> SyncToken {
        let mut token = self.gen_unverified_sync_token();
        token.set_verify_flush();
        token
    }

    /// `num_update_shared_image_no_fence_calls()`.
    pub fn num_update_shared_image_no_fence_calls(&self) -> usize {
        self.state.borrow().num_update_shared_image_no_fence_calls
    }

    /// `MostRecentGeneratedToken()`.
    pub fn most_recent_generated_token(&self) -> SyncToken {
        self.state.borrow().most_recent_generated_token
    }

    /// `MostRecentDestroyTokens()`.
    pub fn most_recent_destroy_tokens(&self) -> Vec<SyncToken> {
        self.state.borrow().most_recent_destroy_tokens.clone()
    }

    /// `MostRecentSize()`.
    pub fn most_recent_size(&self) -> Size {
        self.state.borrow().most_recent_size
    }

    /// `shared_image_count()`.
    pub fn shared_image_count(&self) -> usize {
        self.state.borrow().shared_images.len()
    }

    /// `CheckSharedImageExists(mailbox)`.
    pub fn check_shared_image_exists(&self, mailbox: &Mailbox) -> bool {
        self.state.borrow().shared_images.contains(mailbox)
    }

    /// `emulate_client_provided_native_buffer()`: images that are created
    /// without a handle get a native buffer type, as if the client gave one.
    pub fn emulate_client_provided_native_buffer(&self) {
        self.state
            .borrow_mut()
            .emulate_client_provided_native_buffer = true;
    }

    /// `SetFailSharedImageCreationWithBufferUsage(value)`.
    pub fn set_fail_shared_image_creation_with_buffer_usage(&self, value: bool) {
        self.state
            .borrow_mut()
            .fail_shared_image_creation_with_buffer_usage = value;
    }

    /// Runs the callbacks that `signal_sync_token` queued, in order. The C++
    /// fake posts them to the message loop, and the tests run it.
    pub fn run_posted_callbacks(&self) {
        let callbacks = std::mem::take(&mut self.state.borrow_mut().posted_callbacks);
        for callback in callbacks {
            callback();
        }
    }
}

impl SharedImageInterface for TestSharedImageInterface {
    fn update_shared_image(&self, sync_token: &SyncToken, mailbox: &Mailbox) {
        let mut state = self.state.borrow_mut();
        assert!(state.shared_images.contains(mailbox));
        state.num_update_shared_image_no_fence_calls += 1;
        drop(state);
        self.log
            .borrow_mut()
            .push(FakeCall::UpdateSharedImage(*sync_token, *mailbox));
    }

    fn update_shared_image_with_fence(
        &self,
        sync_token: &SyncToken,
        _acquire_fence: Option<Box<GpuFence>>,
        mailbox: &Mailbox,
    ) {
        assert!(self.state.borrow().shared_images.contains(mailbox));
        self.log
            .borrow_mut()
            .push(FakeCall::UpdateSharedImage(*sync_token, *mailbox));
    }

    fn copy_to_gpu_memory_buffer(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox) {
        self.log
            .borrow_mut()
            .push(FakeCall::CopyToGpuMemoryBuffer(sync_tokens, *mailbox));
    }

    fn copy_to_gpu_memory_buffer_async(
        &self,
        sync_tokens: Vec<SyncToken>,
        mailbox: &Mailbox,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.log
            .borrow_mut()
            .push(FakeCall::CopyToGpuMemoryBuffer(sync_tokens, *mailbox));
        callback(true);
    }

    fn copy_native_gmb_to_shared_memory_async(
        &self,
        _buffer_handle: GpuMemoryBufferHandle,
        _memory_region: UnsafeSharedMemoryRegion,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        callback(true);
    }

    fn destroy_shared_image(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox) {
        {
            let mut state = self.state.borrow_mut();
            state.shared_images.remove(mailbox);
            state.most_recent_destroy_tokens = sync_tokens.clone();
        }
        self.log
            .borrow_mut()
            .push(FakeCall::DestroySharedImage(sync_tokens, *mailbox));
    }

    fn gen_unverified_sync_token(&self) -> SyncToken {
        TestSharedImageInterface::gen_unverified_sync_token(self)
    }

    fn verify_sync_token(&self, sync_token: &mut SyncToken) {
        sync_token.set_verify_flush();
    }

    fn can_verify_sync_token(&self, _sync_token: &SyncToken) -> bool {
        true
    }

    fn verify_flush(&self) {
        self.log.borrow_mut().push(FakeCall::VerifyFlush);
    }

    fn signal_sync_token(&self, sync_tokens: Vec<SyncToken>, callback: OnceClosure) {
        self.state.borrow_mut().posted_callbacks.push(callback);
        self.log
            .borrow_mut()
            .push(FakeCall::SignalSyncToken(sync_tokens));
    }
}

/// The fake's GL interface state.
struct Gles2State {
    waited_sync_tokens: Vec<SyncToken>,
    next_texture_id: u32,
    next_fence_id: u32,
    release_id: u64,
}

/// `viz::TestGLES2Interface` and the mock of the GL calls in the C++ tests: it
/// records the calls in a [`CallLog`], and makes textures and fences with
/// counting IDs. The first texture has ID 11.
pub struct TestGles2Interface {
    log: CallLog,
    command_buffer_id: u64,
    state: RefCell<Gles2State>,
}

impl TestGles2Interface {
    /// A new GL fake that records its calls in `log`.
    pub fn new(log: CallLog) -> Self {
        Self {
            log,
            command_buffer_id: 3,
            state: RefCell::new(Gles2State {
                waited_sync_tokens: Vec::new(),
                next_texture_id: 10,
                next_fence_id: 1,
                release_id: 0,
            }),
        }
    }

    /// The tokens that were waited on, in order.
    pub fn waited_sync_tokens(&self) -> Vec<SyncToken> {
        self.state.borrow().waited_sync_tokens.clone()
    }

    /// Forgets the tokens that were waited on.
    pub fn clear_waited_sync_tokens(&self) {
        self.state.borrow_mut().waited_sync_tokens.clear();
    }

    /// The next token of this GL context.
    fn next_token(&self, verified: bool) -> SyncToken {
        let mut state = self.state.borrow_mut();
        state.release_id += 1;
        let mut token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(self.command_buffer_id),
            state.release_id,
        );
        if verified {
            token.set_verify_flush();
        }
        token
    }
}

impl InterfaceBase for TestGles2Interface {
    fn gen_sync_token_chromium(&self) -> SyncToken {
        self.next_token(true)
    }

    fn gen_unverified_sync_token_chromium(&self) -> SyncToken {
        self.next_token(false)
    }

    fn wait_sync_token_chromium(&self, sync_token: &SyncToken) {
        self.state.borrow_mut().waited_sync_tokens.push(*sync_token);
        self.log
            .borrow_mut()
            .push(FakeCall::WaitSyncToken(*sync_token));
    }
}

impl GLES2Interface for TestGles2Interface {
    fn create_and_tex_storage_2d_shared_image_chromium(&self, mailbox: &Mailbox) -> u32 {
        let mut state = self.state.borrow_mut();
        state.next_texture_id += 1;
        let texture = state.next_texture_id;
        drop(state);
        self.log
            .borrow_mut()
            .push(FakeCall::CreateAndTexStorage2D(*mailbox, texture));
        texture
    }

    fn begin_shared_image_access_direct_chromium(&self, texture: u32, mode: u32) {
        self.log
            .borrow_mut()
            .push(FakeCall::BeginSharedImageAccessDirect(texture, mode));
    }

    fn end_shared_image_access_direct_chromium(&self, texture: u32) {
        self.log
            .borrow_mut()
            .push(FakeCall::EndSharedImageAccessDirect(texture));
    }

    fn delete_textures(&self, textures: &[u32]) {
        self.log
            .borrow_mut()
            .push(FakeCall::DeleteTextures(textures.to_vec()));
    }

    fn create_gpu_fence_chromium(&self) -> u32 {
        let mut state = self.state.borrow_mut();
        let fence = state.next_fence_id;
        state.next_fence_id += 1;
        drop(state);
        self.log.borrow_mut().push(FakeCall::CreateGpuFence(fence));
        fence
    }

    fn destroy_gpu_fence_chromium(&self, gpu_fence_id: u32) {
        self.log
            .borrow_mut()
            .push(FakeCall::DestroyGpuFence(gpu_fence_id));
    }

    fn flush(&self) {
        self.log.borrow_mut().push(FakeCall::Flush);
    }

    fn finish(&self) {
        self.log.borrow_mut().push(FakeCall::Finish);
    }
}

/// The fake raster interface, `viz::TestRasterInterface`. It counts its tokens
/// from 1, and records the tokens it waits on.
pub struct TestRasterInterface {
    command_buffer_id: Cell<u64>,
    next_insert_fence_sync: Cell<u64>,
    waited_sync_tokens: RefCell<Vec<SyncToken>>,
}

impl TestRasterInterface {
    /// A new raster fake, with command buffer ID 2.
    pub fn new() -> Self {
        Self {
            command_buffer_id: Cell::new(2),
            next_insert_fence_sync: Cell::new(1),
            waited_sync_tokens: RefCell::new(Vec::new()),
        }
    }

    /// `set_command_buffer_id`.
    pub fn set_command_buffer_id(&self, command_buffer_id: u64) {
        self.command_buffer_id.set(command_buffer_id);
    }

    /// `waited_sync_tokens()`: the tokens with data that were waited on.
    pub fn waited_sync_tokens(&self) -> Vec<SyncToken> {
        self.waited_sync_tokens.borrow().clone()
    }

    /// `ClearWaitedSyncTokens()`.
    pub fn clear_waited_sync_tokens(&self) {
        self.waited_sync_tokens.borrow_mut().clear();
    }

    /// The next token of this fake, with the count that it has.
    fn next_token(&self, verified: bool) -> SyncToken {
        let count = self.next_insert_fence_sync.get();
        self.next_insert_fence_sync.set(count + 1);
        let mut token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(self.command_buffer_id.get()),
            count,
        );
        if verified {
            token.set_verify_flush();
        }
        token
    }
}

impl Default for TestRasterInterface {
    fn default() -> Self {
        Self::new()
    }
}

impl InterfaceBase for TestRasterInterface {
    fn gen_sync_token_chromium(&self) -> SyncToken {
        self.next_token(true)
    }

    fn gen_unverified_sync_token_chromium(&self) -> SyncToken {
        self.next_token(false)
    }

    fn wait_sync_token_chromium(&self, sync_token: &SyncToken) {
        if sync_token.has_data() {
            self.waited_sync_tokens.borrow_mut().push(*sync_token);
        }
    }
}

/// `viz::TestContextSupport`: the sync point client ID is a setting, and the
/// callbacks are kept until `run_sync_point_callbacks`.
pub struct TestContextSupport {
    client_id: Cell<SyncPointClientId>,
    callbacks: RefCell<Vec<OnceClosure>>,
}

impl TestContextSupport {
    /// A new context support, with the client ID of command buffer 1.
    pub fn new() -> Self {
        Self {
            client_id: Cell::new(SyncPointClientId::new(
                CommandBufferNamespace::GPU_IO,
                CommandBufferId::from_unsafe_value(1),
            )),
            callbacks: RefCell::new(Vec::new()),
        }
    }

    /// `set_sync_point_client_id`.
    pub fn set_sync_point_client_id(&self, client_id: SyncPointClientId) {
        self.client_id.set(client_id);
    }

    /// Runs the callbacks that were kept, in order.
    pub fn run_sync_point_callbacks(&self) {
        let callbacks = std::mem::take(&mut *self.callbacks.borrow_mut());
        for callback in callbacks {
            callback();
        }
    }
}

impl Default for TestContextSupport {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextSupport for TestContextSupport {
    fn signal_sync_token(&self, _sync_token: &SyncToken, callback: OnceClosure) {
        self.callbacks.borrow_mut().push(callback);
    }

    fn is_sync_token_signaled(&self, _sync_token: &SyncToken) -> bool {
        true
    }

    fn get_sync_point_client_id(&self) -> SyncPointClientId {
        self.client_id.get()
    }

    fn get_gpu_fence(&self, _gpu_fence_id: u32, _callback: Box<dyn FnOnce(Option<Box<GpuFence>>)>) {
        // The fake never makes a fence, so the callback is dropped, as in the C++.
    }
}

/// The fake WebGPU interface. It records each call in words, and makes
/// reservations with IDs that count from 1.
pub struct TestWebGpuInterface {
    log: CallLog,
    next_id: Cell<u32>,
    command_buffer_id: u64,
    release_id: Cell<u64>,
}

impl TestWebGpuInterface {
    /// A new WebGPU fake that records its calls in `log`.
    pub fn new(log: CallLog) -> Self {
        Self {
            log,
            next_id: Cell::new(1),
            command_buffer_id: 4,
            release_id: Cell::new(0),
        }
    }

    fn record(&self, text: String) {
        self.log.borrow_mut().push(FakeCall::WebGpu(text));
    }

    fn next_reservation_id(&self) -> u32 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }
}

impl InterfaceBase for TestWebGpuInterface {
    fn gen_sync_token_chromium(&self) -> SyncToken {
        let count = self.release_id.get() + 1;
        self.release_id.set(count);
        let mut token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(self.command_buffer_id),
            count,
        );
        token.set_verify_flush();
        token
    }

    fn gen_unverified_sync_token_chromium(&self) -> SyncToken {
        let count = self.release_id.get() + 1;
        self.release_id.set(count);
        SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(self.command_buffer_id),
            count,
        )
    }

    fn wait_sync_token_chromium(&self, sync_token: &SyncToken) {
        self.record(format!("wait {sync_token}"));
    }
}

impl WebGPUInterface for TestWebGpuInterface {
    fn reserve_texture(&self, device: WGPUDevice, desc: &TextureDescriptor) -> ReservedTexture {
        let id = self.next_reservation_id();
        self.record(format!(
            "reserve_texture device={} usage={:#x}",
            device.0, desc.usage
        ));
        ReservedTexture {
            texture: WGPUTexture(u64::from(id)),
            id,
            generation: 1,
            device_id: 1,
            device_generation: 1,
        }
    }

    fn reserve_buffer(&self, device: WGPUDevice, desc: &BufferDescriptor) -> ReservedBuffer {
        let id = self.next_reservation_id();
        self.record(format!(
            "reserve_buffer device={} usage={:#x}",
            device.0, desc.usage
        ));
        ReservedBuffer {
            buffer: WGPUBuffer(u64::from(id)),
            id,
            generation: 1,
            device_id: 1,
            device_generation: 1,
        }
    }

    fn associate_mailbox(
        &self,
        device_id: u32,
        device_generation: u32,
        id: u32,
        generation: u32,
        usage: u64,
        internal_usage: u64,
        view_formats: &[u32],
        flags: MailboxFlags,
        mailbox: &Mailbox,
    ) {
        self.record(format!(
            "associate_mailbox {device_id}.{device_generation} {id}.{generation} usage={usage:#x} internal={internal_usage:#x} formats={view_formats:?} flags={flags:?} mailbox={}",
            mailbox.to_debug_string()
        ));
    }

    fn associate_mailbox_for_buffer(
        &self,
        device_id: u32,
        device_generation: u32,
        id: u32,
        generation: u32,
        usage: u64,
        mailbox: &Mailbox,
    ) {
        self.record(format!(
            "associate_mailbox_for_buffer {device_id}.{device_generation} {id}.{generation} usage={usage:#x} mailbox={}",
            mailbox.to_debug_string()
        ));
    }

    fn dissociate_mailbox(&self, texture_id: u32, texture_generation: u32) {
        self.record(format!(
            "dissociate_mailbox {texture_id}.{texture_generation}"
        ));
    }

    fn dissociate_mailbox_for_buffer(&self, buffer_id: u32, buffer_generation: u32) {
        self.record(format!(
            "dissociate_mailbox_for_buffer {buffer_id}.{buffer_generation}"
        ));
    }

    fn dissociate_mailbox_for_present(
        &self,
        device_id: u32,
        device_generation: u32,
        texture_id: u32,
        texture_generation: u32,
    ) {
        self.record(format!(
            "dissociate_mailbox_for_present {device_id}.{device_generation} {texture_id}.{texture_generation}"
        ));
    }
}

/// An unused handle info, for the tests that need a `GpuMemoryBufferHandleInfo`
/// of a shared memory buffer.
pub fn shared_memory_handle_info(
    format: SharedImageFormat,
    size: Size,
) -> GpuMemoryBufferHandleInfo {
    GpuMemoryBufferHandleInfo::new(create_gmb_handle(format, size), BufferUsage::GpuRead)
}

/// The metadata of a test image, for the tests that build exports.
pub fn metadata_for(format: SharedImageFormat, usage: SharedImageUsageSet) -> SharedImageMetadata {
    SharedImageMetadata {
        format,
        size: Size::new(256, 256),
        color_space: ui_gfx_s3::color_space::ColorSpace::create_srgb(),
        surface_origin: ui_gfx_s1::surface_origin::SurfaceOrigin::TopLeft,
        alpha_type: third_party_api::skia::AlphaType::Opaque,
        usage,
        array_layers: 1,
    }
}
