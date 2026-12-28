// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/shared_image_pool.h` and `.cc`.
//!
//! The C++ `SharedImagePoolBase` and the template `SharedImagePool<T>` are one
//! generic type here: [`PoolInner`]. [`SharedImagePool`] owns it, destroys the
//! service side pool when it is dropped, and dereferences to it. The C++
//! `ClientImage` is [`ClientImage`]; a client type that adds data to it
//! implements [`PoolImage`].
//!
//! The reclaim timer is a task posted to a [`TaskQueue`], which is the sequence
//! that the pool runs on. The C++ `base::OneShotTimer` is a posted task whose id
//! is kept, and it is cancelled when the pool is dropped.
//!
//! The calls that the pool makes on `gpu::SharedImageInterface` are the trait
//! [`PoolSharedImageInterface`]. [`SharedImageInterfaceForPool`] makes them on
//! the interface of `gpu-command-buffer-s9`.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::SystemRandom;
use chromium_mojom::bindings::{self, PendingRemote, Receiver};
use chromium_mojom::gpu::ipc::common::shared_image_pool_client_interface::SharedImagePoolClientInterface;
use components_viz_s1::shared_image_format::SharedImageFormat;
use gpu_command_buffer_client_s1::client_shared_image::ClientSharedImage;
use gpu_command_buffer_client_s1::mailbox::TracingImportance;
use gpu_command_buffer_client_s1::shared_image_info::SharedImageInfo;
use gpu_command_buffer_client_s1::shared_image_trace_utils::{
    MemoryAllocatorDumpGuid, ProcessMemoryDump as SharedImageProcessMemoryDump,
};
use gpu_command_buffer_client_s1::shared_image_usage::SharedImageUsageSet;
use gpu_command_buffer_client_s1::sync_token::SyncToken;
use gpu_command_buffer_s3::shared_image_pool_id::SharedImagePoolId;
use gpu_command_buffer_s9::gpu::command_buffer::client::shared_image_interface::SharedImageInterface;
use gpu_vulkan_s1::surface_handle::NULL_SURFACE_HANDLE;
use third_party_api::skia::AlphaType;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s3::color_space::ColorSpace;

/// `gpu::ImageInfo`: what the shared images of a pool have in common.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageInfo {
    pub size: Size,
    pub format: SharedImageFormat,
    pub usage: SharedImageUsageSet,
    pub color_space: ColorSpace,
    pub surface_origin: SurfaceOrigin,
    pub alpha_type: AlphaType,
    pub buffer_usage: Option<BufferUsage>,
    pub is_software: bool,
}

impl ImageInfo {
    /// The first C++ constructor. The color space is the default one, the
    /// origin is top left and the alpha type is premultiplied, as the C++
    /// member initializers say.
    pub fn new(
        size: Size,
        format: SharedImageFormat,
        usage: SharedImageUsageSet,
        buffer_usage: Option<BufferUsage>,
        is_software: bool,
    ) -> Self {
        Self {
            size,
            format,
            usage,
            color_space: ColorSpace::default(),
            surface_origin: SurfaceOrigin::TopLeft,
            alpha_type: AlphaType::Premul,
            buffer_usage,
            is_software,
        }
    }

    /// The second C++ constructor, with the color space, origin and alpha type.
    #[allow(clippy::too_many_arguments)]
    pub fn with_color_space(
        size: Size,
        format: SharedImageFormat,
        usage: SharedImageUsageSet,
        color_space: ColorSpace,
        surface_origin: SurfaceOrigin,
        alpha_type: AlphaType,
        buffer_usage: Option<BufferUsage>,
        is_software: bool,
    ) -> Self {
        Self {
            size,
            format,
            usage,
            color_space,
            surface_origin,
            alpha_type,
            buffer_usage,
            is_software,
        }
    }
}

/// `gpu::ClientImage`: a reference counted shared image that a pool keeps. A
/// client type that adds data to it embeds one and implements [`PoolImage`].
pub struct ClientImage {
    shared_image: Rc<ClientSharedImage>,
    /// Waited on before the image is used. Also the destruction sync token of
    /// the shared image, unless the subclass manages it.
    sync_token: Cell<SyncToken>,
    /// When the image was last released into the pool.
    last_used_time: Cell<TimeTicks>,
    /// The pool this image belongs to.
    pool_id: Cell<SharedImagePoolId>,
    /// Set by a subclass that has its own logic for the destruction sync token.
    subclass_manages_destruction_sync_token: Cell<bool>,
}

impl ClientImage {
    /// `ClientImage(shared_image)`. The sync token starts as the creation sync
    /// token of the shared image.
    ///
    /// # Panics
    ///
    /// The C++ `CHECK(shared_image_)` is not needed: the argument is never null.
    pub fn new(shared_image: Rc<ClientSharedImage>) -> Self {
        let sync_token = shared_image.creation_sync_token();
        Self {
            shared_image,
            sync_token: Cell::new(sync_token),
            last_used_time: Cell::new(TimeTicks::default()),
            pool_id: Cell::new(SharedImagePoolId::default()),
            subclass_manages_destruction_sync_token: Cell::new(false),
        }
    }

    /// `GetSharedImage()`.
    pub fn shared_image(&self) -> &Rc<ClientSharedImage> {
        &self.shared_image
    }

    /// `GetSyncToken()`: the token to wait on before the image is used.
    pub fn sync_token(&self) -> SyncToken {
        self.sync_token.get()
    }

    /// `SetReleaseSyncToken(release_sync_token)`: the token to wait on before
    /// the image is reused or destroyed.
    pub fn set_release_sync_token(&self, release_sync_token: SyncToken) {
        self.sync_token.set(release_sync_token);
    }

    /// `GetPoolIdForTesting()`.
    pub fn pool_id_for_testing(&self) -> SharedImagePoolId {
        self.pool_id.get()
    }

    /// Sets `subclass_manages_destruction_sync_token_`.
    pub fn set_subclass_manages_destruction_sync_token(&self, value: bool) {
        self.subclass_manages_destruction_sync_token.set(value);
    }

    /// `OnMemoryDump(pmd, parent_path)`: the size of this image, and the dump
    /// of its shared image, which is linked to the image's dump. The C++ method
    /// is virtual; here a client type cannot override it.
    ///
    /// # Panics
    ///
    /// Panics if `parent_path` is empty, as the C++ `CHECK` does.
    pub fn on_memory_dump(&self, pmd: &mut dyn ClientImageMemoryDump, parent_path: &str) {
        assert!(
            !parent_path.is_empty(),
            "the parent path of a memory dump is not empty"
        );
        let dump_name = format!(
            "{parent_path}/shared_image_pool_{}/client_image_0x{:X}",
            self.pool_id.get().to_string_repr(),
            std::ptr::from_ref(self) as usize
        );
        let shared = &self.shared_image;
        let memory_size = shared.format().estimated_size_in_bytes(shared.size());
        pmd.add_size_scalar(&dump_name, memory_size as u64);
        let dump_guid = MemoryAllocatorDumpGuid::from_name(&dump_name);
        let mut forward = ForwardDump(pmd);
        shared.on_memory_dump(
            &mut forward,
            dump_guid,
            TracingImportance::ClientOwner as i32,
        );
    }
}

impl Drop for ClientImage {
    /// `~ClientImage()`: the sync token becomes the destruction sync token of
    /// the shared image, unless the subclass manages it.
    fn drop(&mut self) {
        if !self.subclass_manages_destruction_sync_token.get() {
            self.shared_image
                .update_destruction_sync_token(&self.sync_token.get());
        }
    }
}

/// The client image type of a pool, the template parameter `ClientImageType`
/// of the C++ `SharedImagePool`. [`ClientImage`] itself implements it.
pub trait PoolImage {
    /// `MakeRefCounted<ClientImageType>(shared_image)`. The caller puts the
    /// result in an `Rc`.
    fn from_shared_image(shared_image: Rc<ClientSharedImage>) -> Self
    where
        Self: Sized;

    /// The [`ClientImage`] that this type embeds.
    fn client_image(&self) -> &ClientImage;
}

impl PoolImage for ClientImage {
    fn from_shared_image(shared_image: Rc<ClientSharedImage>) -> Self {
        ClientImage::new(shared_image)
    }

    fn client_image(&self) -> &ClientImage {
        self
    }
}

/// The part of `base::trace_event::ProcessMemoryDump` that the dump of a client
/// image uses: the allocator dump of the image with its size, and the calls
/// that the dump of the shared image makes.
pub trait ClientImageMemoryDump {
    /// `CreateAllocatorDump(dump_name)`, then
    /// `AddScalar(kNameSize, kUnitsBytes, size_bytes)`.
    fn add_size_scalar(&mut self, dump_name: &str, size_bytes: u64);

    /// `CreateSharedGlobalAllocatorDump(guid)`.
    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid);

    /// `AddOwnershipEdge(source, target, importance)`.
    fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    );
}

/// Passes the calls of the dump of a shared image on to a
/// [`ClientImageMemoryDump`]. The shared image dump takes its own trait object.
struct ForwardDump<'a, P: ?Sized>(&'a mut P);

impl<P: ClientImageMemoryDump + ?Sized> SharedImageProcessMemoryDump for ForwardDump<'_, P> {
    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid) {
        self.0.create_shared_global_allocator_dump(guid);
    }

    fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    ) {
        self.0.add_ownership_edge(source, target, importance);
    }
}

/// The calls that the pool makes on `gpu::SharedImageInterface`.
pub trait PoolSharedImageInterface {
    /// `CreateSharedImage(info, kNullSurfaceHandle)` when `buffer_usage` is
    /// `None`, and `CreateSharedImage(info, kNullSurfaceHandle, buffer_usage)`
    /// otherwise. The second returns `None` when the service fails.
    fn create_shared_image(
        &self,
        info: &SharedImageInfo,
        buffer_usage: Option<BufferUsage>,
    ) -> Option<Rc<ClientSharedImage>>;

    /// `CreateSharedImageForSoftwareCompositor(info)`.
    fn create_shared_image_for_software_compositor(
        &self,
        info: &SharedImageInfo,
    ) -> Rc<ClientSharedImage>;

    /// `CreateSharedImagePool(pool_id, client_remote)`.
    fn create_shared_image_pool(
        &self,
        pool_id: &SharedImagePoolId,
        client_remote: PendingRemote<dyn SharedImagePoolClientInterface>,
    );

    /// `DestroySharedImagePool(pool_id)`.
    fn destroy_shared_image_pool(&self, pool_id: &SharedImagePoolId);
}

/// Makes the calls of the pool on the interface of `gpu-command-buffer-s9`.
pub struct SharedImageInterfaceForPool(pub Rc<dyn SharedImageInterface>);

impl PoolSharedImageInterface for SharedImageInterfaceForPool {
    fn create_shared_image(
        &self,
        info: &SharedImageInfo,
        buffer_usage: Option<BufferUsage>,
    ) -> Option<Rc<ClientSharedImage>> {
        match buffer_usage {
            Some(usage) => self.0.create_shared_image_with_buffer_usage_without_pool(
                info,
                NULL_SURFACE_HANDLE,
                usage,
            ),
            None => Some(
                self.0
                    .create_shared_image_without_pool(info, NULL_SURFACE_HANDLE),
            ),
        }
    }

    fn create_shared_image_for_software_compositor(
        &self,
        info: &SharedImageInfo,
    ) -> Rc<ClientSharedImage> {
        self.0.create_shared_image_for_software_compositor(info)
    }

    fn create_shared_image_pool(
        &self,
        pool_id: &SharedImagePoolId,
        client_remote: PendingRemote<dyn SharedImagePoolClientInterface>,
    ) {
        self.0.create_shared_image_pool(pool_id, client_remote);
    }

    fn destroy_shared_image_pool(&self, pool_id: &SharedImagePoolId) {
        self.0.destroy_shared_image_pool(pool_id);
    }
}

/// The state of a pool that its calls change.
struct PoolState<I> {
    image_info: ImageInfo,
    /// Pool of available images. The last one is reused first.
    image_pool: Vec<Rc<I>>,
}

/// `SharedImagePoolBase` and `SharedImagePool<ClientImageType>`: the pool.
pub struct PoolInner<I> {
    pool_id: SharedImagePoolId,
    /// The sequence that the pool runs on, and where its timer runs.
    queue: TaskQueue,
    sii: Rc<dyn PoolSharedImageInterface>,
    /// Maximum size of the pool. `None` means no limit.
    max_pool_size: Option<u8>,
    unused_resource_expiration_time: Option<TimeDelta>,
    debug_label: String,
    state: RefCell<PoolState<I>>,
    /// The id of the posted reclaim task, while it is pending.
    reclaim_timer: Cell<Option<TaskId>>,
    /// Receives the calls of the service side pool. Set by the constructor.
    receiver: RefCell<Option<Receiver<dyn SharedImagePoolClientInterface>>>,
    /// Weak reference to this pool, which the timer and the client keep.
    self_weak: Weak<PoolInner<I>>,
}

/// `gpu::SharedImagePool<ClientImageType>`. It is owned by a box, and it derefs
/// to [`PoolInner`], which has the methods of the pool.
pub struct SharedImagePool<I = ClientImage> {
    inner: Rc<PoolInner<I>>,
}

impl<I: PoolImage + 'static> SharedImagePool<I> {
    /// `SharedImagePool::Create(image_info, sii, debug_label, max_pool_size,
    /// unused_resource_expiration_time)`. The pool and its receiver run on
    /// `queue`. The service side pool is created with a fresh pool id.
    ///
    /// The C++ `CHECK(sii)` is not needed: `sii` is never null.
    pub fn create(
        image_info: &ImageInfo,
        sii: Rc<dyn PoolSharedImageInterface>,
        debug_label: &str,
        max_pool_size: Option<u8>,
        unused_resource_expiration_time: Option<TimeDelta>,
        queue: &TaskQueue,
    ) -> Box<Self> {
        let pool_id = SharedImagePoolId::create(&SystemRandom);
        let inner = Rc::new_cyclic(|weak| PoolInner {
            pool_id,
            queue: queue.clone(),
            sii,
            max_pool_size,
            unused_resource_expiration_time,
            debug_label: debug_label.to_string(),
            state: RefCell::new(PoolState {
                image_info: image_info.clone(),
                image_pool: Vec::new(),
            }),
            reclaim_timer: Cell::new(None),
            receiver: RefCell::new(None),
            self_weak: weak.clone(),
        });
        let (client_remote, client_receiver) =
            bindings::pipe::<dyn SharedImagePoolClientInterface>(queue);
        let receiver = client_receiver.bind(Rc::new(PoolClient {
            pool: Rc::downgrade(&inner),
        }));
        let weak = Rc::downgrade(&inner);
        receiver.set_disconnect_handler(move || {
            if let Some(pool) = weak.upgrade() {
                pool.clear();
            }
        });
        *inner.receiver.borrow_mut() = Some(receiver);
        inner.sii.create_shared_image_pool(&pool_id, client_remote);
        Box::new(Self { inner })
    }
}

impl<I> Deref for SharedImagePool<I> {
    type Target = PoolInner<I>;

    fn deref(&self) -> &PoolInner<I> {
        &self.inner
    }
}

impl<I> Drop for SharedImagePool<I> {
    /// `~SharedImagePool()`: destroys the service side pool. The images are
    /// released when the pool's state is dropped, as the base destructor does.
    fn drop(&mut self) {
        self.inner
            .sii
            .destroy_shared_image_pool(&self.inner.pool_id);
    }
}

impl<I> Drop for PoolInner<I> {
    /// `~OneShotTimer()`: stops the reclaim task.
    fn drop(&mut self) {
        if let Some(id) = self.reclaim_timer.get() {
            self.queue.cancel(id);
        }
    }
}

/// The client object of the service side pool. The service calls it when the
/// pool is cleared on its side.
struct PoolClient<I> {
    pool: Weak<PoolInner<I>>,
}

impl<I: PoolImage + 'static> SharedImagePoolClientInterface for PoolClient<I> {
    fn on_clear_pool(&self) {
        if let Some(pool) = self.pool.upgrade() {
            pool.clear();
        }
    }
}

/// The `ImageInfo` of a shared image, as the C++ `GetImageInfo` in the anonymous
/// namespace builds it.
fn get_image_info(image: &ClientImage) -> ImageInfo {
    let shared = image.shared_image();
    ImageInfo {
        size: shared.size(),
        format: shared.format(),
        usage: shared.usage(),
        color_space: *shared.color_space(),
        surface_origin: shared.surface_origin(),
        alpha_type: shared.alpha_type(),
        buffer_usage: shared.buffer_usage(),
        is_software: shared.is_software(),
    }
}

/// The `SharedImageInfo` for the pool's images. The C++ constructor checks that
/// a premultiplied alpha is not used with a multi-planar format that does not
/// prefer an external sampler. The C++ crashes then; this returns `None`.
fn shared_image_info(info: &ImageInfo, debug_label: &str) -> Option<SharedImageInfo> {
    SharedImageInfo::new(
        info.format,
        info.size,
        info.color_space,
        info.surface_origin,
        info.alpha_type,
        info.usage,
        debug_label,
        1,
    )
    .ok()
}

impl<I: PoolImage + 'static> PoolInner<I> {
    /// `SharedImagePoolBase::IsReclaimTimerRunningForTesting` and the timer
    /// state of `MaybePostUnusedResourcesReclaimTask`.
    fn is_reclaim_timer_running(&self) -> bool {
        self.reclaim_timer
            .get()
            .is_some_and(|id| self.queue.is_pending(id))
    }

    /// `GetPoolSizeForTesting()`.
    pub fn pool_size_for_testing(&self) -> usize {
        self.state.borrow().image_pool.len()
    }

    /// `IsReclaimTimerRunningForTesting()`.
    pub fn is_reclaim_timer_running_for_testing(&self) -> bool {
        self.is_reclaim_timer_running()
    }

    /// `EstimatedSizeInBytes()`, as a number of bytes.
    pub fn estimated_size_in_bytes(&self) -> usize {
        self.state
            .borrow()
            .image_pool
            .iter()
            .map(|image| {
                image
                    .client_image()
                    .shared_image()
                    .estimated_size_in_bytes()
            })
            .sum()
    }

    /// `OnMemoryDump(pmd, parent_path)`: the dump of each image in the pool.
    pub fn on_memory_dump(&self, pmd: &mut dyn ClientImageMemoryDump, parent_path: &str) {
        for image in &self.state.borrow().image_pool {
            image.client_image().on_memory_dump(pmd, parent_path);
        }
    }

    /// `GetImageInfo()`: the info that the clients create images with.
    pub fn image_info(&self) -> ImageInfo {
        self.state.borrow().image_info.clone()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<PoolInner<I>> {
        self.self_weak.clone()
    }

    /// `GetImage()`: takes an image from the pool, or creates one when the pool
    /// is empty. Returns `None` when the shared image cannot be created.
    pub fn get_image(&self) -> Option<Rc<I>> {
        let pooled = self.state.borrow_mut().image_pool.pop();
        if let Some(image) = pooled {
            return Some(image);
        }
        let shared_image = self.create_shared_image_internal()?;
        let image = Rc::new(I::from_shared_image(shared_image));
        let client = image.client_image();
        client.pool_id.set(self.pool_id);
        client.last_used_time.set(self.queue.now_ticks());
        Some(image)
    }

    /// `ReleaseImage(image)`: puts the image back into the pool, unless the
    /// image does not match the pool's info or the pool is full. A full pool
    /// destroys the image.
    ///
    /// # Panics
    ///
    /// Panics if the image belongs to another pool with the same info, or if
    /// another reference to it is alive. These are the C++ `CHECK`s.
    pub fn release_image(&self, image: Rc<I>) {
        let info = get_image_info(image.client_image());
        let matches = info == self.state.borrow().image_info;
        if !matches {
            return;
        }
        assert_eq!(
            image.client_image().pool_id.get(),
            self.pool_id,
            "an image was released into a pool it does not belong to"
        );
        assert!(
            Rc::strong_count(&image) == 1,
            "an image was released while other references to it are alive"
        );
        let mut state = self.state.borrow_mut();
        let has_room = match self.max_pool_size {
            None => true,
            Some(max) => state.image_pool.len() < usize::from(max),
        };
        if has_room {
            image
                .client_image()
                .last_used_time
                .set(self.queue.now_ticks());
            state.image_pool.push(image);
            drop(state);
            self.maybe_post_unused_resources_reclaim_task();
        }
    }

    /// `Clear()`: destroys all the images in the pool.
    pub fn clear(&self) {
        let images = std::mem::take(&mut self.state.borrow_mut().image_pool);
        drop(images);
    }

    /// `Reconfigure(image_info)`: when the info changes, the pool is cleared and
    /// takes the new info. The max size is not changed.
    pub fn reconfigure(&self, image_info: &ImageInfo) {
        let same = self.state.borrow().image_info == *image_info;
        if same {
            return;
        }
        self.clear();
        self.state.borrow_mut().image_info = image_info.clone();
    }

    /// `CreateSharedImageInternal()`: a new shared image of the pool's info.
    fn create_shared_image_internal(&self) -> Option<Rc<ClientSharedImage>> {
        let info = self.state.borrow().image_info.clone();
        let label = self.debug_label.as_str();
        if info.is_software {
            let shared_info = shared_image_info(&info, &format!("{label}Software"))?;
            Some(
                self.sii
                    .create_shared_image_for_software_compositor(&shared_info),
            )
        } else if let Some(buffer_usage) = info.buffer_usage {
            // A mappable shared image. Once shared image usage is merged with
            // buffer usage, both paths are one.
            let shared_info = shared_image_info(&info, &format!("{label}Mappable"))?;
            self.sii
                .create_shared_image(&shared_info, Some(buffer_usage))
        } else {
            let shared_info = shared_image_info(&info, label)?;
            self.sii.create_shared_image(&shared_info, None)
        }
    }

    /// `MaybePostUnusedResourcesReclaimTask()`: starts the reclaim timer when
    /// it is not running, the pool has images and an expiration time is set.
    fn maybe_post_unused_resources_reclaim_task(&self) {
        let Some(expiration_time) = self.unused_resource_expiration_time else {
            return;
        };
        if self.is_reclaim_timer_running() || self.state.borrow().image_pool.is_empty() {
            return;
        }
        let weak = self.self_weak.clone();
        let id = self.queue.post_delayed(expiration_time, move || {
            if let Some(pool) = weak.upgrade() {
                pool.clear_old_unused_resources(expiration_time);
            }
        });
        self.reclaim_timer.set(Some(id));
    }

    /// `ClearOldUnusedResources()`: destroys the images that were unused for at
    /// least `expiration_time`, then starts the timer again. The timer only runs
    /// when an expiration time is set, so the C++ `CHECK` on it is the argument.
    fn clear_old_unused_resources(&self, expiration_time: TimeDelta) {
        let now = self.queue.now_ticks();
        let old = std::mem::take(&mut self.state.borrow_mut().image_pool);
        let (expired, kept): (Vec<Rc<I>>, Vec<Rc<I>>) = old
            .into_iter()
            .partition(|image| now - image.client_image().last_used_time.get() >= expiration_time);
        self.state.borrow_mut().image_pool = kept;
        // The expired images are destroyed here, after the state is back.
        drop(expired);
        self.maybe_post_unused_resources_reclaim_task();
    }
}

#[cfg(test)]
mod tests;
