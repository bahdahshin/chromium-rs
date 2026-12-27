// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/shared_image_interface.h` and `.cc`.
//!
//! The C++ class has no state of its own. Its virtual methods are the trait
//! [`SharedImageInterface`]. Its non-virtual methods that have a body are
//! trait methods with a default body, or free functions. Its default bodies
//! that are `NOTREACHED()` in C++ panic here, with the same meaning.
//!
//! The class is reference counted. The C++ `Release()` is the drop of the last
//! `Rc`. The holder that keeps a weak reference to the interface is
//! [`SharedImageInterfaceHolder`]. The base data of the class (the holder) is
//! [`SharedImageInterfaceBase`], which each implementation embeds.
//!
//! Operating system calls are not in this crate. The shared memory that
//! `CreateSharedMemoryRegionFromSIInfo` makes comes from a
//! [`SharedMemoryFactory`] that the caller passes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::gpu::ipc::common::shared_image_pool_client_interface::SharedImagePoolClientInterface;
use components_viz_s1::shared_image_format::SharedImageFormat;
use components_viz_s1::shared_image_format_utils::{
    shared_memory_row_size_for_shared_image_format, shared_memory_size_for_shared_image_format,
};
use gpu_command_buffer_client_s1::client_shared_image::{ClientSharedImage, ExportedSharedImage};
use gpu_command_buffer_client_s1::interfaces::{OnceClosure, WritableSharedMemoryMapping};
use gpu_command_buffer_client_s1::mailbox::Mailbox;
use gpu_command_buffer_client_s1::shared_image_capabilities::SharedImageCapabilities;
use gpu_command_buffer_client_s1::shared_image_info::SharedImageInfo;
use gpu_command_buffer_client_s1::shared_image_usage::{
    is_valid_client_usage, SharedImageUsageSet, SHARED_IMAGE_USAGE_CPU_READ,
    SHARED_IMAGE_USAGE_CPU_WRITE_ONLY,
};
use gpu_command_buffer_client_s1::sync_token::SyncToken;
use gpu_command_buffer_s3::shared_image_pool_id::SharedImagePoolId;
use gpu_vulkan_s1::surface_handle::SurfaceHandle;
use third_party_api::skia::AlphaType;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;

/// `gpu::GpuChannelLostObserver`, declared in `gpu/ipc/client/gpu_channel_observer.h`,
/// which no crate has. The trait has the one member of that class, the pure
/// virtual `OnGpuChannelLost()`.
pub trait GpuChannelLostObserver {
    /// `OnGpuChannelLost()`: the GPU channel that the interface uses is lost.
    fn on_gpu_channel_lost(&self);
}

/// The operating system calls that `CreateSharedMemoryRegionFromSIInfo` makes:
/// `base::UnsafeSharedMemoryRegion::Create` and `Map`.
pub trait SharedMemoryFactory {
    /// `base::UnsafeSharedMemoryRegion::Create(size)`. The region is invalid
    /// when the creation fails.
    fn create_region(&self, size: usize) -> UnsafeSharedMemoryRegion;

    /// `UnsafeSharedMemoryRegion::Map()`. `None` when the mapping fails, which
    /// is the `IsValid()` check of the C++ code.
    fn map(&self, region: &UnsafeSharedMemoryRegion) -> Option<WritableSharedMemoryMapping>;
}

/// `gpu::SharedImageInterface`: an interface to create shared images and swap
/// chains that other APIs can import. Its methods take `&self`, since the
/// interface is shared. The C++ overloads have distinct names here, and the
/// name says the extra parameter.
///
/// The interface is asynchronous, as `GLES2Interface` is: the commands run on
/// the service side later, and SyncTokens order them.
///
/// Methods that the C++ class gives a `NOTREACHED()` body panic when they are
/// called without an override.
pub trait SharedImageInterface {
    /// `CreateSharedImage(si_info, surface_handle, pool_id)`. Never returns
    /// null.
    fn create_shared_image(
        &self,
        si_info: &SharedImageInfo,
        surface_handle: SurfaceHandle,
        pool_id: Option<SharedImagePoolId>,
    ) -> Rc<ClientSharedImage>;

    /// `CreateSharedImage(si_info, surface_handle)`: the pool is `None`.
    fn create_shared_image_without_pool(
        &self,
        si_info: &SharedImageInfo,
        surface_handle: SurfaceHandle,
    ) -> Rc<ClientSharedImage> {
        self.create_shared_image(si_info, surface_handle, None)
    }

    /// `CreateSharedImage(si_info, pixel_data)`. The pixels are the data that
    /// `glTexImage2D` takes for a texture of the same format. Returns `None`
    /// when `pixel_data` is too big for IPC.
    fn create_shared_image_from_pixels(
        &self,
        si_info: &SharedImageInfo,
        pixel_data: &[u8],
    ) -> Option<Rc<ClientSharedImage>>;

    /// `CreateSharedImage(si_info, surface_handle, buffer_usage, pool_id)`.
    /// Returns `None` when the GPU memory buffer cannot be created. The C++
    /// method is virtual with a `NOTREACHED()` body.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn create_shared_image_with_buffer_usage(
        &self,
        si_info: &SharedImageInfo,
        surface_handle: SurfaceHandle,
        buffer_usage: BufferUsage,
        pool_id: Option<SharedImagePoolId>,
    ) -> Option<Rc<ClientSharedImage>> {
        let _ = (si_info, surface_handle, buffer_usage, pool_id);
        unreachable!(
            "SharedImageInterface::CreateSharedImage with a buffer usage is not overridden"
        )
    }

    /// `CreateSharedImage(si_info, surface_handle, buffer_usage)`: the pool is
    /// `None`.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override
    /// [`SharedImageInterface::create_shared_image_with_buffer_usage`].
    fn create_shared_image_with_buffer_usage_without_pool(
        &self,
        si_info: &SharedImageInfo,
        surface_handle: SurfaceHandle,
        buffer_usage: BufferUsage,
    ) -> Option<Rc<ClientSharedImage>> {
        self.create_shared_image_with_buffer_usage(si_info, surface_handle, buffer_usage, None)
    }

    /// `CreateSharedImage(si_info, surface_handle, buffer_usage, buffer_handle)`:
    /// the image is made from a buffer that already holds all planes of
    /// `si_info`. The client can clone the GPU memory buffer handle of the
    /// result.
    fn create_shared_image_from_buffer(
        &self,
        si_info: &SharedImageInfo,
        surface_handle: SurfaceHandle,
        buffer_usage: BufferUsage,
        buffer_handle: GpuMemoryBufferHandle,
    ) -> Rc<ClientSharedImage>;

    /// `CreateSharedImage(si_info, buffer_handle)`: the image is made from an
    /// existing buffer.
    fn create_shared_image_from_gpu_memory_buffer(
        &self,
        si_info: &SharedImageInfo,
        buffer_handle: GpuMemoryBufferHandle,
    ) -> Rc<ClientSharedImage>;

    /// `CreateSharedImageForMLTensor`. The size is the one that the tensor
    /// shape gives, and `usage` must include `WEBNN_SHARED_TENSOR`.
    fn create_shared_image_for_ml_tensor(
        &self,
        debug_label: String,
        format: SharedImageFormat,
        size: &Size,
        usage: SharedImageUsageSet,
    ) -> Rc<ClientSharedImage>;

    /// `CreateSharedImageForSoftwareCompositor`: an image with the usage
    /// `CPU_WRITE_ONLY`, in a shared memory buffer.
    fn create_shared_image_for_software_compositor(
        &self,
        si_info: &SharedImageInfo,
    ) -> Rc<ClientSharedImage>;

    /// `UpdateSharedImage(sync_token, mailbox)`: the buffer of the image was
    /// changed on the CPU or by an external device, after `sync_token` is
    /// released.
    fn update_shared_image(&self, sync_token: &SyncToken, mailbox: &Mailbox);

    /// `UpdateSharedImage(sync_token, acquire_fence, mailbox)`. When the fence
    /// is not `None`, the GPU waits on it before it uses the image.
    fn update_shared_image_with_fence(
        &self,
        sync_token: &SyncToken,
        acquire_fence: Option<Box<GpuFence>>,
        mailbox: &Mailbox,
    );

    /// `CopyToGpuMemoryBuffer(sync_tokens, mailbox)`.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn copy_to_gpu_memory_buffer(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox) {
        let _ = (sync_tokens, mailbox);
        unreachable!("SharedImageInterface::CopyToGpuMemoryBuffer is not overridden")
    }

    /// `CopyToGpuMemoryBufferAsync(sync_tokens, mailbox, callback)`. The
    /// callback gets whether the copy worked.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn copy_to_gpu_memory_buffer_async(
        &self,
        sync_tokens: Vec<SyncToken>,
        mailbox: &Mailbox,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let _ = (sync_tokens, mailbox, callback);
        unreachable!("SharedImageInterface::CopyToGpuMemoryBufferAsync is not overridden")
    }

    /// `CopyNativeGmbToSharedMemoryAsync(buffer_handle, memory_region,
    /// callback)`. The callback gets whether the copy worked.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn copy_native_gmb_to_shared_memory_async(
        &self,
        buffer_handle: GpuMemoryBufferHandle,
        memory_region: UnsafeSharedMemoryRegion,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let _ = (buffer_handle, memory_region, callback);
        unreachable!("SharedImageInterface::CopyNativeGmbToSharedMemoryAsync is not overridden")
    }

    /// `DestroySharedImage(sync_tokens, mailbox)`: the mailbox can no longer
    /// name the image once `sync_tokens` are released.
    fn destroy_shared_image(&self, sync_tokens: Vec<SyncToken>, mailbox: &Mailbox);

    /// `ImportSharedImage(exported_shared_image)`. It is released with
    /// `DestroySharedImage`, as the images that `CreateSharedImage` makes.
    fn import_shared_image(
        &self,
        exported_shared_image: ExportedSharedImage,
    ) -> Rc<ClientSharedImage>;

    /// `GenUnverifiedSyncToken()`.
    fn gen_unverified_sync_token(&self) -> SyncToken;

    /// `GenVerifiedSyncToken()`.
    fn gen_verified_sync_token(&self) -> SyncToken;

    /// `VerifySyncToken(sync_token)`.
    fn verify_sync_token(&self, sync_token: &mut SyncToken);

    /// `CanVerifySyncToken(sync_token)`: whether this client can verify it.
    fn can_verify_sync_token(&self, sync_token: &SyncToken) -> bool;

    /// `VerifyFlush()`: a synchronous round trip, so that everything up to now
    /// is visible to the service.
    fn verify_flush(&self);

    /// `VerifySyncTokens(sync_token_range)`. Verifies each token that is not
    /// yet verified. A token without data is marked as verified. A flush is
    /// needed only when a token can be verified, and then it runs once.
    fn verify_sync_tokens<'a, I>(&self, sync_token_range: I)
    where
        Self: Sized,
        I: IntoIterator<Item = &'a mut SyncToken>,
    {
        self.verify_sync_tokens_with(sync_token_range, |sync_token| sync_token);
    }

    /// `VerifySyncTokens(range, proj)`: `proj` gives the token of each element,
    /// for example `|p| p.as_mut()` for boxed tokens.
    fn verify_sync_tokens_with<'a, I, T, P>(&self, sync_token_range: I, mut proj: P)
    where
        Self: Sized,
        I: IntoIterator<Item = T>,
        P: FnMut(T) -> &'a mut SyncToken,
    {
        let mut flush_required = false;
        for element in sync_token_range {
            let sync_token = proj(element);
            if sync_token.verified_flush() {
                continue;
            }

            if !sync_token.has_data() {
                sync_token.set_verify_flush();
                continue;
            }

            if self.can_verify_sync_token(sync_token) {
                flush_required = true;

                sync_token.set_verify_flush();
            }
        }

        if flush_required {
            self.verify_flush();
        }
    }

    /// `WaitSyncToken(sync_token)`: the commands after this call wait until
    /// `sync_token` is released. The wait is sent with the next flush.
    fn wait_sync_token(&self, sync_token: &SyncToken);

    /// `SignalSyncToken(sync_tokens, callback)`: runs `callback` on the calling
    /// thread once all `sync_tokens` are released.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn signal_sync_token(&self, sync_tokens: Vec<SyncToken>, callback: OnceClosure) {
        let _ = (sync_tokens, callback);
        unreachable!("SharedImageInterface::SignalSyncToken is not overridden")
    }

    /// `NotifyMailboxAdded(...)`: an existing mailbox with this metadata can be
    /// passed to `DestroySharedImage`. Returns `None` by default.
    #[allow(clippy::too_many_arguments)]
    fn notify_mailbox_added(
        &self,
        mailbox: &Mailbox,
        format: SharedImageFormat,
        size: &Size,
        color_space: &ColorSpace,
        surface_origin: SurfaceOrigin,
        alpha_type: AlphaType,
        usage: SharedImageUsageSet,
        texture_target: u32,
        debug_label: &str,
    ) -> Option<Rc<ClientSharedImage>> {
        let _ = (
            mailbox,
            format,
            size,
            color_space,
            surface_origin,
            alpha_type,
            usage,
            texture_target,
            debug_label,
        );
        None
    }

    /// `IsLost()`: whether the backing context was lost.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn is_lost(&self) -> bool {
        unreachable!("SharedImageInterface::IsLost is not overridden")
    }

    /// `AddGpuChannelLostObserver(observer)`. Returns whether the observer was
    /// added. The interface keeps a weak reference, as the C++ keeps a raw
    /// pointer that the caller owns.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn add_gpu_channel_lost_observer(&self, observer: Weak<dyn GpuChannelLostObserver>) -> bool {
        let _ = observer;
        unreachable!("SharedImageInterface::AddGpuChannelLostObserver is not overridden")
    }

    /// `RemoveGpuChannelLostObserver(observer)`: the observer is identified by
    /// the allocation it points to.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn remove_gpu_channel_lost_observer(&self, observer: &Weak<dyn GpuChannelLostObserver>) {
        let _ = observer;
        unreachable!("SharedImageInterface::RemoveGpuChannelLostObserver is not overridden")
    }

    /// `GetCapabilities()`.
    fn get_capabilities(&self) -> &SharedImageCapabilities;

    /// `CreateSharedImagePool(pool_id, client_remote)`: asks the service to
    /// make a pool and connects it to the client side.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn create_shared_image_pool(
        &self,
        pool_id: &SharedImagePoolId,
        client_remote: PendingRemote<dyn SharedImagePoolClientInterface>,
    ) {
        let _ = (pool_id, client_remote);
        unreachable!("SharedImageInterface::CreateSharedImagePool is not overridden")
    }

    /// `DestroySharedImagePool(pool_id)`: destroys the service side pool.
    ///
    /// # Panics
    ///
    /// Panics when an implementation does not override it.
    fn destroy_shared_image_pool(&self, pool_id: &SharedImagePoolId) {
        let _ = pool_id;
        unreachable!("SharedImageInterface::DestroySharedImagePool is not overridden")
    }
}

/// `gpu::SharedImageInterfaceHolder`: a weak reference to the interface, which
/// the holder hands out only while the interface is alive.
///
/// The C++ holder has a lock because it is shared between threads. This
/// crate's objects are used on one thread, so there is no lock.
pub struct SharedImageInterfaceHolder {
    sii: RefCell<Option<Weak<dyn SharedImageInterface>>>,
}

impl SharedImageInterfaceHolder {
    /// `SharedImageInterfaceHolder(sii)`.
    pub fn new(sii: Weak<dyn SharedImageInterface>) -> Self {
        Self {
            sii: RefCell::new(Some(sii)),
        }
    }

    /// `Get()`: the interface, or `None` after it was destroyed.
    pub fn get(&self) -> Option<Rc<dyn SharedImageInterface>> {
        self.sii.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `OnDestroy()`: the interface is being destroyed, so the holder forgets
    /// it.
    fn on_destroy(&self) {
        *self.sii.borrow_mut() = None;
    }
}

/// The data of `gpu::SharedImageInterface` that every implementation has: its
/// holder. Create it with [`SharedImageInterfaceBase::new`], from the weak
/// reference of the object that embeds it (`Rc::new_cyclic`).
///
/// Dropping the base is the end of the C++ `Release()`: the holder forgets the
/// interface before the object is freed.
pub struct SharedImageInterfaceBase {
    holder: Rc<SharedImageInterfaceHolder>,
}

impl SharedImageInterfaceBase {
    /// `SharedImageInterface()`: makes the holder for `this`.
    pub fn new(this: Weak<dyn SharedImageInterface>) -> Self {
        Self {
            holder: Rc::new(SharedImageInterfaceHolder::new(this)),
        }
    }

    /// The holder `holder_` of the C++ class. The holder can outlive the
    /// interface, as the C++ `scoped_refptr` does.
    pub fn holder(&self) -> Rc<SharedImageInterfaceHolder> {
        Rc::clone(&self.holder)
    }
}

impl Drop for SharedImageInterfaceBase {
    fn drop(&mut self) {
        self.holder.on_destroy();
    }
}

/// `SharedImageInterface::Release() const`: gives up one reference. The last
/// reference frees the interface, and the [`SharedImageInterfaceBase`] of it
/// first makes the holder forget the interface, as the C++ `OnDestroy()` does.
pub fn release<T: SharedImageInterface + ?Sized>(sii: Rc<T>) {
    drop(sii);
}

/// `SharedImageInterface::CreateSharedMemoryRegionFromSIInfo`: makes a shared
/// memory region for the format and size of `si_info`. It returns the mapping
/// and the handle of the region. The usage must be `CPU_WRITE_ONLY`.
///
/// The handle's stride is the row size of plane 0.
///
/// # Panics
///
/// Panics when the size of the buffer or the row size cannot be computed, when
/// the region cannot be created or mapped (the C++ code terminates the
/// process because it is out of memory), and when the region cannot be given a
/// handle. Debug builds also check the usage with `debug_assert!`.
pub fn create_shared_memory_region_from_si_info(
    si_info: &SharedImageInfo,
    shared_memory: &dyn SharedMemoryFactory,
) -> (WritableSharedMemoryMapping, GpuMemoryBufferHandle) {
    debug_assert!(
        is_valid_client_usage(si_info.usage),
        "usage {:?}",
        si_info.usage
    );
    debug_assert_eq!(
        si_info.usage,
        SharedImageUsageSet::from(SHARED_IMAGE_USAGE_CPU_WRITE_ONLY)
    );

    let buffer_size = match shared_memory_size_for_shared_image_format(si_info.format, si_info.size)
    {
        Some(size) => size,
        None => panic!("the size of the shared memory buffer of a SharedImage is not known"),
    };
    let region = shared_memory.create_region(buffer_size);
    if !region.is_valid() {
        // base::TerminateBecauseOutOfMemory(buffer_size)
        panic!("out of memory: a shared memory region of {buffer_size} bytes cannot be created");
    }

    let mapping = match shared_memory.map(&region) {
        Some(mapping) => mapping,
        // base::TerminateBecauseOutOfMemory(buffer_size)
        None => {
            panic!("out of memory: a shared memory region of {buffer_size} bytes cannot be mapped")
        }
    };

    let row_size = match shared_memory_row_size_for_shared_image_format(
        si_info.format,
        0,
        si_info.size.width(),
    ) {
        Some(row_size) => row_size,
        None => panic!("the row size of a SharedImage with this format is not known"),
    };
    let mut handle = match GpuMemoryBufferHandle::from_shared_memory_region(region) {
        Some(handle) => handle,
        None => panic!("the shared memory region of a SharedImage is not valid"),
    };
    handle.offset = 0;
    // static_cast<int32_t>(row size), stored in the uint32_t stride.
    handle.stride = row_size as i32 as u32;

    (mapping, handle)
}

/// `SharedImageInterface::GetCpuSIUsage(buffer_usage)`: the CPU usages that a
/// buffer with this usage needs.
pub fn get_cpu_si_usage(buffer_usage: BufferUsage) -> SharedImageUsageSet {
    match buffer_usage {
        BufferUsage::GpuRead
        | BufferUsage::Scanout
        | BufferUsage::ScanoutFrontRendering
        | BufferUsage::ScanoutVdaWrite
        | BufferUsage::ProtectedScanout
        | BufferUsage::ProtectedScanoutVdaWrite => SharedImageUsageSet::default(),
        BufferUsage::ScanoutVeaCpuRead => SHARED_IMAGE_USAGE_CPU_READ.into(),
        BufferUsage::ScanoutCameraReadWrite
        | BufferUsage::ScanoutCpuReadWrite
        | BufferUsage::GpuReadCpuReadWrite
        | BufferUsage::CameraAndCpuReadWrite
        | BufferUsage::VeaReadCameraAndCpuReadWrite => {
            SharedImageUsageSet::from(SHARED_IMAGE_USAGE_CPU_READ)
                | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs::File;

    use chromium_base::token::Token;
    use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
    use components_viz_s1::shared_image_format::SinglePlaneFormat;
    use gpu_command_buffer_client_s1::shared_image_usage::SHARED_IMAGE_USAGE_GLES2_READ;
    use gpu_command_buffer_client_s1::sync_token::CommandBufferId;

    use super::*;

    /// A test interface. The methods that the tests do not call panic.
    struct FakeInterface {
        base: SharedImageInterfaceBase,
        capabilities: SharedImageCapabilities,
        can_verify: bool,
        flushes: Cell<u32>,
    }

    impl FakeInterface {
        fn new_cyclic(can_verify: bool) -> Rc<Self> {
            Rc::new_cyclic(|weak: &Weak<FakeInterface>| FakeInterface {
                base: SharedImageInterfaceBase::new(weak.clone()),
                capabilities: SharedImageCapabilities::default(),
                can_verify,
                flushes: Cell::new(0),
            })
        }
    }

    impl SharedImageInterface for FakeInterface {
        fn create_shared_image(
            &self,
            _: &SharedImageInfo,
            _: SurfaceHandle,
            _: Option<SharedImagePoolId>,
        ) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn create_shared_image_from_pixels(
            &self,
            _: &SharedImageInfo,
            _: &[u8],
        ) -> Option<Rc<ClientSharedImage>> {
            unreachable!("not used by the tests")
        }
        fn create_shared_image_from_buffer(
            &self,
            _: &SharedImageInfo,
            _: SurfaceHandle,
            _: BufferUsage,
            _: GpuMemoryBufferHandle,
        ) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn create_shared_image_from_gpu_memory_buffer(
            &self,
            _: &SharedImageInfo,
            _: GpuMemoryBufferHandle,
        ) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn create_shared_image_for_ml_tensor(
            &self,
            _: String,
            _: SharedImageFormat,
            _: &Size,
            _: SharedImageUsageSet,
        ) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn create_shared_image_for_software_compositor(
            &self,
            _: &SharedImageInfo,
        ) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn update_shared_image(&self, _: &SyncToken, _: &Mailbox) {
            unreachable!("not used by the tests")
        }
        fn update_shared_image_with_fence(
            &self,
            _: &SyncToken,
            _: Option<Box<GpuFence>>,
            _: &Mailbox,
        ) {
            unreachable!("not used by the tests")
        }
        fn destroy_shared_image(&self, _: Vec<SyncToken>, _: &Mailbox) {
            unreachable!("not used by the tests")
        }
        fn import_shared_image(&self, _: ExportedSharedImage) -> Rc<ClientSharedImage> {
            unreachable!("not used by the tests")
        }
        fn gen_unverified_sync_token(&self) -> SyncToken {
            unreachable!("not used by the tests")
        }
        fn gen_verified_sync_token(&self) -> SyncToken {
            unreachable!("not used by the tests")
        }
        fn verify_sync_token(&self, _: &mut SyncToken) {
            unreachable!("not used by the tests")
        }
        fn can_verify_sync_token(&self, _: &SyncToken) -> bool {
            self.can_verify
        }
        fn verify_flush(&self) {
            self.flushes.set(self.flushes.get() + 1);
        }
        fn wait_sync_token(&self, _: &SyncToken) {
            unreachable!("not used by the tests")
        }
        fn get_capabilities(&self) -> &SharedImageCapabilities {
            &self.capabilities
        }
    }

    /// Makes a region of `/dev/null` and maps a zeroed buffer of its size.
    struct FakeSharedMemory {
        created_size: Cell<Option<usize>>,
    }

    impl SharedMemoryFactory for FakeSharedMemory {
        fn create_region(&self, size: usize) -> UnsafeSharedMemoryRegion {
            self.created_size.set(Some(size));
            let file = File::open("/dev/null").expect("/dev/null opens");
            UnsafeSharedMemoryRegion::new(file.into(), size, Token::default())
        }

        fn map(&self, region: &UnsafeSharedMemoryRegion) -> Option<WritableSharedMemoryMapping> {
            Some(Box::new(vec![0u8; region.size()]))
        }
    }

    fn token(release_count: u64, verified: bool) -> SyncToken {
        let mut sync_token = SyncToken::new(
            CommandBufferNamespace::GPU_IO,
            CommandBufferId::from_unsafe_value(7),
            release_count,
        );
        if verified {
            sync_token.set_verify_flush();
        }
        sync_token
    }

    #[test]
    fn cpu_usage_of_each_buffer_usage() {
        let none = SharedImageUsageSet::default();
        let read = SharedImageUsageSet::from(SHARED_IMAGE_USAGE_CPU_READ);
        let read_write = read | SHARED_IMAGE_USAGE_CPU_WRITE_ONLY;
        assert_eq!(get_cpu_si_usage(BufferUsage::GpuRead), none);
        assert_eq!(get_cpu_si_usage(BufferUsage::Scanout), none);
        assert_eq!(get_cpu_si_usage(BufferUsage::ScanoutFrontRendering), none);
        assert_eq!(get_cpu_si_usage(BufferUsage::ScanoutVdaWrite), none);
        assert_eq!(get_cpu_si_usage(BufferUsage::ProtectedScanout), none);
        assert_eq!(
            get_cpu_si_usage(BufferUsage::ProtectedScanoutVdaWrite),
            none
        );
        assert_eq!(get_cpu_si_usage(BufferUsage::ScanoutVeaCpuRead), read);
        assert_eq!(
            get_cpu_si_usage(BufferUsage::ScanoutCameraReadWrite),
            read_write
        );
        assert_eq!(
            get_cpu_si_usage(BufferUsage::ScanoutCpuReadWrite),
            read_write
        );
        assert_eq!(
            get_cpu_si_usage(BufferUsage::GpuReadCpuReadWrite),
            read_write
        );
        assert_eq!(
            get_cpu_si_usage(BufferUsage::CameraAndCpuReadWrite),
            read_write
        );
        assert_eq!(
            get_cpu_si_usage(BufferUsage::VeaReadCameraAndCpuReadWrite),
            read_write
        );
    }

    #[test]
    fn holder_gives_the_interface_until_it_is_dropped() {
        let interface = FakeInterface::new_cyclic(false);
        let holder = interface.base.holder();
        assert!(holder.get().is_some());
        drop(interface);
        assert!(holder.get().is_none());
    }

    #[test]
    fn verify_sync_tokens_flushes_once_for_tokens_that_can_be_verified() {
        let interface = FakeInterface::new_cyclic(true);
        let mut without_data = SyncToken::default();
        let mut with_data = token(3, false);
        let mut already_verified = token(4, true);
        interface.verify_sync_tokens(vec![
            &mut without_data,
            &mut with_data,
            &mut already_verified,
        ]);
        assert!(without_data.verified_flush());
        assert!(with_data.verified_flush());
        assert!(already_verified.verified_flush());
        assert_eq!(interface.flushes.get(), 1);
    }

    #[test]
    fn verify_sync_tokens_without_verifiable_tokens_does_not_flush() {
        let interface = FakeInterface::new_cyclic(false);
        let mut with_data = token(3, false);
        interface.verify_sync_tokens(vec![&mut with_data]);
        assert!(!with_data.verified_flush());
        assert_eq!(interface.flushes.get(), 0);
    }

    #[test]
    fn verify_sync_tokens_with_projection_reaches_boxed_tokens() {
        let interface = FakeInterface::new_cyclic(true);
        let mut boxed = [Box::new(token(5, false))];
        interface.verify_sync_tokens_with(boxed.iter_mut(), |b| b.as_mut());
        assert!(boxed[0].verified_flush());
        assert_eq!(interface.flushes.get(), 1);
    }

    #[test]
    fn notify_mailbox_added_returns_none_by_default() {
        let interface = FakeInterface::new_cyclic(false);
        let image = interface.notify_mailbox_added(
            &Mailbox::default(),
            SinglePlaneFormat::RGBA_8888,
            &Size::new(1, 1),
            &ColorSpace::default(),
            SurfaceOrigin::TopLeft,
            AlphaType::Premul,
            SharedImageUsageSet::from(SHARED_IMAGE_USAGE_GLES2_READ),
            0,
            "label",
        );
        assert!(image.is_none());
    }

    #[test]
    fn shared_memory_region_has_the_size_and_the_row_stride_of_the_format() {
        let memory = FakeSharedMemory {
            created_size: Cell::new(None),
        };
        let si_info = SharedImageInfo::new_with_default_origin(
            SinglePlaneFormat::RGBA_8888,
            Size::new(10, 10),
            ColorSpace::default(),
            SharedImageUsageSet::from(SHARED_IMAGE_USAGE_CPU_WRITE_ONLY),
            "test",
            1,
        );
        let (mut mapping, handle) = create_shared_memory_region_from_si_info(&si_info, &memory);
        assert_eq!(memory.created_size.get(), Some(400));
        assert_eq!((*mapping).as_mut().len(), 400);
        assert_eq!(handle.offset, 0);
        assert_eq!(handle.stride, 40);
        assert_eq!(handle.region().map(|region| region.size()), Some(400));
    }
}
