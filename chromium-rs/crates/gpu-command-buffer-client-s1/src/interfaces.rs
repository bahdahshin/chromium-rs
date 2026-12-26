// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interfaces that `client_shared_image.cc` calls, as traits with only the
//! methods that it uses. These headers are not ported themselves:
//!
//! - `gpu/command_buffer/client/interface_base.h`: [`InterfaceBase`]
//! - `gpu/command_buffer/client/gles2_interface.h`: [`GLES2Interface`]
//! - `gpu/command_buffer/client/webgpu_interface.h`: [`WebGPUInterface`]
//! - `gpu/command_buffer/client/context_support.h`: [`ContextSupport`]
//! - `gpu/command_buffer/client/shared_image_interface.h`:
//!   [`SharedImageInterface`] and [`SharedImageInterfaceHolder`]
//! - `gpu/command_buffer/client/internal/mappable_buffer_shared_memory.h` and
//!   `mappable_buffer_native_pixmap.h`: [`MappableBufferFactory`]
//!
//! The methods take `&self`, since several objects share an interface. The C++
//! passes a sync token to them as a pointer to its bytes. Here it is a
//! [`SyncToken`].

use std::rc::{Rc, Weak};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use components_viz_s1::shared_image_format::SharedImageFormat;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

use crate::mailbox::Mailbox;
use crate::mappable_buffer::MappableBuffer;
use crate::sync_token::{SyncPointClientId, SyncToken};

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `gpu::InterfaceBase`. The raster interface has no other calls here.
pub trait InterfaceBase {
    /// `GenSyncTokenCHROMIUM`: a verified token.
    fn gen_sync_token_chromium(&self) -> SyncToken;
    /// `GenUnverifiedSyncTokenCHROMIUM`.
    fn gen_unverified_sync_token_chromium(&self) -> SyncToken;
    /// `WaitSyncTokenCHROMIUM`.
    fn wait_sync_token_chromium(&self, sync_token: &SyncToken);
}

/// `gpu::gles2::GLES2Interface`.
pub trait GLES2Interface: InterfaceBase {
    /// `CreateAndTexStorage2DSharedImageCHROMIUM`: the ID of the texture.
    fn create_and_tex_storage_2d_shared_image_chromium(&self, mailbox: &Mailbox) -> u32;
    /// `BeginSharedImageAccessDirectCHROMIUM`.
    fn begin_shared_image_access_direct_chromium(&self, texture: u32, mode: u32);
    /// `EndSharedImageAccessDirectCHROMIUM`.
    fn end_shared_image_access_direct_chromium(&self, texture: u32);
    /// `DeleteTextures`.
    fn delete_textures(&self, textures: &[u32]);
    /// `CreateGpuFenceCHROMIUM`.
    fn create_gpu_fence_chromium(&self) -> u32;
    /// `DestroyGpuFenceCHROMIUM`.
    fn destroy_gpu_fence_chromium(&self, gpu_fence_id: u32);
    /// `Flush`.
    fn flush(&self);
    /// `Finish`.
    fn finish(&self);
}

/// `gpu::ContextSupport`.
pub trait ContextSupport {
    /// `SignalSyncToken`: runs `callback` when the token is released.
    fn signal_sync_token(&self, sync_token: &SyncToken, callback: OnceClosure);
    /// `IsSyncTokenSignaled`.
    fn is_sync_token_signaled(&self, sync_token: &SyncToken) -> bool;
    /// `GetSyncPointClientId`.
    fn get_sync_point_client_id(&self) -> SyncPointClientId;
    /// `GetGpuFence`.
    fn get_gpu_fence(&self, gpu_fence_id: u32, callback: Box<dyn FnOnce(Option<Box<GpuFence>>)>);
}

/// `gpu::webgpu::MailboxFlags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum MailboxFlags {
    /// `WEBGPU_MAILBOX_NONE`.
    #[default]
    None = 0,
    /// `WEBGPU_MAILBOX_DISCARD`.
    Discard = 1 << 0,
}

/// A `WGPUDevice`. Dawn is not ported, so this is only a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WGPUDevice(pub u64);

/// A `WGPUTexture`, as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WGPUTexture(pub u64);

/// A `WGPUBuffer`, as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WGPUBuffer(pub u64);

/// The bits of `wgpu::TextureUsage` that decide whether an access writes.
pub mod texture_usage {
    /// `wgpu::TextureUsage::CopyDst`.
    pub const COPY_DST: u64 = 0x2;
    /// `wgpu::TextureUsage::StorageBinding`.
    pub const STORAGE_BINDING: u64 = 0x8;
    /// `wgpu::TextureUsage::RenderAttachment`.
    pub const RENDER_ATTACHMENT: u64 = 0x10;
}

/// The members of `wgpu::TextureDescriptor` that are used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureDescriptor {
    /// `usage`, with the bits of `wgpu::TextureUsage`.
    pub usage: u64,
    /// `viewFormats` and `viewFormatCount`, as numbers of `WGPUTextureFormat`.
    pub view_formats: Vec<u32>,
}

/// The members of `wgpu::BufferDescriptor` that are used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BufferDescriptor {
    /// `usage`, with the bits of `wgpu::BufferUsage`.
    pub usage: u64,
}

/// `gpu::webgpu::ReservedTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservedTexture {
    pub texture: WGPUTexture,
    pub id: u32,
    pub generation: u32,
    pub device_id: u32,
    pub device_generation: u32,
}

/// `gpu::webgpu::ReservedBuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservedBuffer {
    pub buffer: WGPUBuffer,
    pub id: u32,
    pub generation: u32,
    pub device_id: u32,
    pub device_generation: u32,
}

/// `gpu::webgpu::WebGPUInterface`.
pub trait WebGPUInterface: InterfaceBase {
    /// `ReserveTexture`.
    fn reserve_texture(&self, device: WGPUDevice, desc: &TextureDescriptor) -> ReservedTexture;
    /// `ReserveBuffer`.
    fn reserve_buffer(&self, device: WGPUDevice, desc: &BufferDescriptor) -> ReservedBuffer;
    /// `AssociateMailbox`.
    #[allow(clippy::too_many_arguments)]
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
    );
    /// `AssociateMailboxForBuffer`.
    fn associate_mailbox_for_buffer(
        &self,
        device_id: u32,
        device_generation: u32,
        id: u32,
        generation: u32,
        usage: u64,
        mailbox: &Mailbox,
    );
    /// `DissociateMailbox`.
    fn dissociate_mailbox(&self, texture_id: u32, texture_generation: u32);
    /// `DissociateMailboxForBuffer`.
    fn dissociate_mailbox_for_buffer(&self, buffer_id: u32, buffer_generation: u32);
    /// `DissociateMailboxForPresent`.
    fn dissociate_mailbox_for_present(
        &self,
        device_id: u32,
        device_generation: u32,
        texture_id: u32,
        texture_generation: u32,
    );
}

/// `gpu::SharedImageInterface`, without the functions that create images.
pub trait SharedImageInterface {
    /// `UpdateSharedImage(sync_token, mailbox)`.
    fn update_shared_image(&self, sync_token: &SyncToken, mailbox: &Mailbox);
    /// `UpdateSharedImage(sync_token, acquire_fence, mailbox)`.
    fn update_shared_image_with_fence(
        &self,
        sync_token: &SyncToken,
        acquire_fence: Option<Box<GpuFence>>,
        mailbox: &Mailbox,
    );
    /// `CopyToGpuMemoryBuffer`.
    fn copy_to_gpu_memory_buffer(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox);
    /// `CopyToGpuMemoryBufferAsync`.
    fn copy_to_gpu_memory_buffer_async(
        &self,
        sync_tokens: Vec<SyncToken>,
        mailbox: &Mailbox,
        callback: Box<dyn FnOnce(bool)>,
    );
    /// `CopyNativeGmbToSharedMemoryAsync`.
    fn copy_native_gmb_to_shared_memory_async(
        &self,
        buffer_handle: GpuMemoryBufferHandle,
        memory_region: UnsafeSharedMemoryRegion,
        callback: Box<dyn FnOnce(bool)>,
    );
    /// `DestroySharedImage`.
    fn destroy_shared_image(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox);
    /// `GenUnverifiedSyncToken`.
    fn gen_unverified_sync_token(&self) -> SyncToken;
    /// `VerifySyncToken`.
    fn verify_sync_token(&self, sync_token: &mut SyncToken);
    /// `CanVerifySyncToken`.
    fn can_verify_sync_token(&self, sync_token: &SyncToken) -> bool;
    /// `VerifyFlush`.
    fn verify_flush(&self);
    /// `SignalSyncToken`: runs `callback` when all tokens are released.
    fn signal_sync_token(&self, sync_tokens: Vec<SyncToken>, callback: OnceClosure);
}

/// `gpu::SharedImageInterfaceHolder`: a weak reference to the interface. The C++
/// interface clears it in its last `Release`, which `Weak` does by itself.
#[derive(Clone)]
pub struct SharedImageInterfaceHolder(Weak<dyn SharedImageInterface>);

impl SharedImageInterfaceHolder {
    /// `SharedImageInterfaceHolder(sii)`.
    pub fn new(sii: &Rc<dyn SharedImageInterface>) -> Self {
        Self(Rc::downgrade(sii))
    }

    /// `SharedImageInterfaceHolder(sii)` for an interface that is owned by an
    /// `Rc` the caller makes with `Rc::new_cyclic`.
    pub fn from_weak(sii: Weak<dyn SharedImageInterface>) -> Self {
        Self(sii)
    }

    /// `Get`: `None` once the interface is gone.
    pub fn get(&self) -> Option<Rc<dyn SharedImageInterface>> {
        self.0.upgrade()
    }
}

/// `base::SingleThreadTaskRunner`, for the copy of a native buffer that must
/// run off the client thread.
pub trait SingleThreadTaskRunner {
    /// `BelongsToCurrentThread`.
    fn belongs_to_current_thread(&self) -> bool;
    /// `PostTask`: runs `task` later on the thread of this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `base::WritableSharedMemoryMapping`: memory that is already mapped.
pub type WritableSharedMemoryMapping = Box<dyn AsMut<[u8]>>;

/// Makes the buffers that `ClientSharedImage` maps. They need operating system
/// calls, so the owner supplies them.
pub trait MappableBufferFactory {
    /// `MappableBufferSharedMemory::CreateFromHandle`.
    fn shared_memory_from_handle(
        &self,
        handle: GpuMemoryBufferHandle,
        size: Size,
        format: SharedImageFormat,
    ) -> Option<Box<dyn MappableBuffer>>;
    /// `MappableBufferSharedMemory::CreateFromMapping`.
    fn shared_memory_from_mapping(
        &self,
        mapping: WritableSharedMemoryMapping,
        size: Size,
        format: SharedImageFormat,
    ) -> Option<Box<dyn MappableBuffer>>;
    /// `MappableBufferNativePixmap::CreateFromHandle`, with the pixmap factory
    /// of Ozone.
    fn native_pixmap_from_handle(
        &self,
        handle: GpuMemoryBufferHandle,
        size: Size,
        format: SharedImageFormat,
        usage: BufferUsage,
    ) -> Option<Box<dyn MappableBuffer>>;
    /// `MappableBufferSharedMemory::AllocateForTesting`.
    fn allocate_for_testing(
        &self,
        size: Size,
        format: SharedImageFormat,
        usage: BufferUsage,
    ) -> GpuMemoryBufferHandle;
}
