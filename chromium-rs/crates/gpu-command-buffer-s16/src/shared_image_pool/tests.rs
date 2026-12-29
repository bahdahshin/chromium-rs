// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gpu/command_buffer/client/shared_image_pool_unittest.cc`. The
//! fixture uses a [`TaskQueue`] in place of `TaskEnvironment` with mock time.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI32, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
use chromium_mojom::gpu::ipc::common::shared_image_pool_client_interface::SharedImagePoolClientInterface;
use components_viz_s1::shared_image_format::SinglePlaneFormat;
use gpu_command_buffer_client_s1::client_shared_image::ClientSharedImage;
use gpu_command_buffer_client_s1::mailbox::TracingImportance;
use gpu_command_buffer_client_s1::shared_image_info::SharedImageInfo;
use gpu_command_buffer_client_s1::shared_image_trace_utils::MemoryAllocatorDumpGuid;
use gpu_command_buffer_client_s1::shared_image_usage::SharedImageUsageSet;
use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_client_s1::test_support::{new_call_log, TestSharedImageInterface};
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;

use super::*;

/// The fake of `gpu::TestSharedImageInterface` that the pool needs. The images
/// come from a client-side fake, and the calls that the C++ mock records are
/// recorded here.
struct FakeSharedImageInterface {
    inner: Rc<TestSharedImageInterface>,
    /// `DoCreateSharedImage(size, format, surface, buffer_usage)` calls.
    do_create_calls: RefCell<Vec<(Size, SharedImageFormat, BufferUsage)>>,
    /// `remote_map_`: the client remote of each service side pool.
    remote_map:
        RefCell<BTreeMap<SharedImagePoolId, PendingRemote<dyn SharedImagePoolClientInterface>>>,
}

impl FakeSharedImageInterface {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            inner: TestSharedImageInterface::new(FeatureList::default(), new_call_log()),
            do_create_calls: RefCell::new(Vec::new()),
            remote_map: RefCell::new(BTreeMap::new()),
        })
    }
}

impl PoolSharedImageInterface for FakeSharedImageInterface {
    fn create_shared_image(
        &self,
        info: &SharedImageInfo,
        buffer_usage: Option<BufferUsage>,
    ) -> Option<Rc<ClientSharedImage>> {
        match buffer_usage {
            Some(usage) => {
                self.do_create_calls
                    .borrow_mut()
                    .push((info.size, info.format, usage));
                self.inner.create_shared_image_with_usage(info, usage)
            }
            None => Some(self.inner.create_shared_image(info)),
        }
    }

    fn create_shared_image_for_software_compositor(
        &self,
        info: &SharedImageInfo,
    ) -> Rc<ClientSharedImage> {
        self.inner.create_shared_image(info)
    }

    fn create_shared_image_pool(
        &self,
        pool_id: &SharedImagePoolId,
        client_remote: PendingRemote<dyn SharedImagePoolClientInterface>,
    ) {
        let mut map = self.remote_map.borrow_mut();
        assert!(!map.contains_key(pool_id), "the pool id is already in use");
        map.insert(*pool_id, client_remote);
    }

    fn destroy_shared_image_pool(&self, pool_id: &SharedImagePoolId) {
        // Dropping the remote closes the pipe. It is dropped after the map
        // borrow ends, since that can run the disconnect handler.
        let removed = self.remote_map.borrow_mut().remove(pool_id);
        drop(removed);
    }
}

/// `ImageInfo info = {size, format, {}}`.
fn info(width: i32, height: i32, format: SharedImageFormat) -> ImageInfo {
    ImageInfo::new(
        Size::new(width, height),
        format,
        SharedImageUsageSet::default(),
        None,
        false,
    )
}

/// `ImageInfo info = {size, format, {}, buffer_usage}`.
fn info_with_buffer_usage(
    width: i32,
    height: i32,
    format: SharedImageFormat,
    buffer_usage: BufferUsage,
) -> ImageInfo {
    ImageInfo::new(
        Size::new(width, height),
        format,
        SharedImageUsageSet::default(),
        Some(buffer_usage),
        false,
    )
}

fn rgba() -> SharedImageFormat {
    SinglePlaneFormat::RGBA_8888
}

fn create_pool<I: PoolImage + 'static>(
    queue: &TaskQueue,
    fake: &Rc<FakeSharedImageInterface>,
    image_info: &ImageInfo,
    max_pool_size: Option<u8>,
    expiration: Option<TimeDelta>,
) -> Box<SharedImagePool<I>> {
    let sii: Rc<dyn PoolSharedImageInterface> = Rc::clone(fake) as Rc<dyn PoolSharedImageInterface>;
    SharedImagePool::<I>::create(
        image_info,
        sii,
        "SIPoolTest",
        max_pool_size,
        expiration,
        queue,
    )
}

/// `TestClientImage` of the C++ tests.
struct TestClientImage {
    base: ClientImage,
    id: i32,
}

impl std::ops::Deref for TestClientImage {
    type Target = ClientImage;

    fn deref(&self) -> &ClientImage {
        &self.base
    }
}

impl PoolImage for TestClientImage {
    fn from_shared_image(shared_image: Rc<ClientSharedImage>) -> Self {
        // `static int i = 0; id = ++i;`
        static LAST_ID: AtomicI32 = AtomicI32::new(0);
        Self {
            base: ClientImage::new(shared_image),
            id: LAST_ID.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }

    fn client_image(&self) -> &ClientImage {
        &self.base
    }
}

/// `ExtendedClientImage` of the C++ tests.
struct ExtendedClientImage {
    base: ClientImage,
    extra_metadata: Cell<i32>,
}

impl std::ops::Deref for ExtendedClientImage {
    type Target = ClientImage;

    fn deref(&self) -> &ClientImage {
        &self.base
    }
}

impl PoolImage for ExtendedClientImage {
    fn from_shared_image(shared_image: Rc<ClientSharedImage>) -> Self {
        Self {
            base: ClientImage::new(shared_image),
            extra_metadata: Cell::new(0),
        }
    }

    fn client_image(&self) -> &ClientImage {
        &self.base
    }
}

impl ExtendedClientImage {
    fn set_metadata(&self, metadata: i32) {
        self.extra_metadata.set(metadata);
    }
}

fn token(fake: &FakeSharedImageInterface) -> SyncToken {
    fake.inner.gen_unverified_sync_token()
}

#[test]
fn verify_image() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    // Verify shared image is created. The C++ `EXPECT_TRUE(... != nullptr)` is
    // implied by the image being present.
    let image = pool.get_image().expect("an image");
    // Verify the SyncToken has data.
    assert!(image.sync_token().has_data());
}

#[test]
fn release_and_recycle_image() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let pool = create_pool::<TestClientImage>(&queue, &fake, &image_info, None, None);

    let image1 = pool.get_image().expect("an image");
    let image1_id = image1.id;
    pool.release_image(image1);
    let recycled_image = pool.get_image().expect("an image");
    let recycled_image_id = recycled_image.id;

    // Check if the recycled image is the same as the one released.
    assert_eq!(recycled_image_id, image1_id);
}

#[test]
fn max_pool_size_behavior() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1024, 768, rgba());
    let max_pool_size = 1;
    let pool =
        create_pool::<TestClientImage>(&queue, &fake, &image_info, Some(max_pool_size), None);

    let image1 = pool.get_image().expect("an image");
    let image2 = pool.get_image().expect("an image");
    let image2_id = image2.id;

    pool.release_image(image1);
    // This image should not be stored as the pool is full.
    pool.release_image(image2);

    let retrieved_image = pool.get_image().expect("an image");
    let retrieved_image_id = retrieved_image.id;
    // The second image should not be the same as retrieved image.
    assert_ne!(retrieved_image_id, image2_id);
}

#[test]
fn max_pool_size_enforcement() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1024, 768, rgba());
    let max_pool_size: u8 = 1;
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, Some(max_pool_size), None);

    let image1 = pool.get_image().expect("an image");
    let image2 = pool.get_image().expect("an image");
    pool.release_image(image1);

    // Should trigger destruction of one image.
    pool.release_image(image2);

    // Pool should not exceed max size.
    assert_eq!(pool.pool_size_for_testing(), usize::from(max_pool_size));
}

#[test]
fn token_consistency_on_reuse() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    let image = pool.get_image().expect("an image");
    let release_token = token(&fake);
    image.set_release_sync_token(release_token);
    pool.release_image(image);

    let reused_image = pool.get_image().expect("an image");
    assert_eq!(reused_image.sync_token(), release_token);
}

#[test]
fn proper_token_handling_before_reuse() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(800, 600, rgba());
    let max_pool_size: u8 = 1;
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, Some(max_pool_size), None);

    let image1 = pool.get_image().expect("an image");
    let image2 = pool.get_image().expect("an image");

    // |image1| will be cached in the pool.
    let release_token1 = token(&fake);
    image1.set_release_sync_token(release_token1);
    pool.release_image(image1);

    // |image2| will be destroyed since the cache is full.
    let release_token2 = token(&fake);
    image2.set_release_sync_token(release_token2);
    pool.release_image(image2);

    // |image3| will be re-used from the pool.
    let image3 = pool.get_image().expect("an image");
    assert_eq!(image3.sync_token(), release_token1);
    assert!(image3.sync_token().has_data());
}

#[test]
fn complex_client_usage() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1280, 720, rgba());
    let pool = create_pool::<ExtendedClientImage>(&queue, &fake, &image_info, None, None);

    let extended_client_image = pool.get_image().expect("an image");

    // Sets additional metadata.
    extended_client_image.set_metadata(42);
    // Verify metadata is set and retrieved correctly
    assert_eq!(extended_client_image.extra_metadata.get(), 42);
    // Verify that the SyncToken within the image is valid.
    assert!(extended_client_image.sync_token().has_data());
}

#[test]
fn discard_image_from_different_pool() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let pool1_info = info(1920, 1080, rgba());
    let pool2_info = info(800, 600, rgba());

    let pool1 = create_pool::<ClientImage>(&queue, &fake, &pool1_info, None, None);
    let pool2 = create_pool::<ClientImage>(&queue, &fake, &pool2_info, None, None);

    let image_from_pool1 = pool1.get_image();
    assert!(image_from_pool1.is_some());

    // Attempt to release this image into pool2 which has different ImageInfo.
    if let Some(image) = image_from_pool1 {
        pool2.release_image(image);
    }

    // Check that pool2 has not accepted the image from pool1 due to mismatched
    // ImageInfo.
    assert_eq!(pool2.pool_size_for_testing(), 0);
}

#[test]
fn reconfigure_pool() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    // Initial ImageInfo.
    let initial_info = info(1920, 1080, rgba());

    // Create the pool with an initial configuration.
    let pool = create_pool::<ClientImage>(&queue, &fake, &initial_info, Some(2), None);

    // Create a different ImageInfo.
    let new_info = info(1280, 720, SinglePlaneFormat::BGRA_8888);

    // Reconfigure with a different ImageInfo.
    pool.reconfigure(&new_info);

    // Verify that the pool was reconfigured.
    assert_eq!(pool.image_info(), new_info);

    // The pool should now return images with the new configuration.
    let image = pool.get_image().expect("an image");
    let shared = image.shared_image();
    assert_eq!(shared.size(), new_info.size);
    assert_eq!(shared.format(), new_info.format);
    assert_eq!(shared.alpha_type(), new_info.alpha_type);
    assert_eq!(shared.is_software(), new_info.is_software);

    // Attempt to reconfigure with the same ImageInfo, which should be a no-op.
    pool.reconfigure(&new_info);

    // Ensure the ImageInfo remains unchanged.
    assert_eq!(pool.image_info(), new_info);

    // Confirm that images created after reconfiguration still follow the new
    // configuration
    let new_image = pool.get_image().expect("an image");
    let new_shared = new_image.shared_image();
    assert_eq!(new_shared.size(), new_info.size);
    assert_eq!(new_shared.format(), new_info.format);
}

#[test]
fn set_release_sync_token() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1024, 768, rgba());
    let pool = create_pool::<TestClientImage>(&queue, &fake, &image_info, None, None);

    // Create a new ClientImage object from the pool.
    let client_image = pool.get_image().expect("an image");

    // Create a dummy SyncToken to simulate release.
    let release_sync_token = SyncToken::new(
        CommandBufferNamespace::GPU_IO,
        CommandBufferId::from_unsafe_value(1),
        12345,
    );

    // Set the release SyncToken.
    client_image.set_release_sync_token(release_sync_token);

    // Verify that the release SyncToken was set correctly.
    assert_eq!(client_image.sync_token(), release_sync_token);
}

#[test]
fn creates_mappable_shared_image_when_buffer_usage_is_set() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    // Define ImageInfo with buffer_usage set.
    let image_info = info_with_buffer_usage(100, 100, rgba(), BufferUsage::GpuRead);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    let image = pool.get_image();

    // Expect CreateSharedImage to be called once, with buffer_usage specified.
    assert_eq!(
        *fake.do_create_calls.borrow(),
        vec![(Size::new(100, 100), rgba(), BufferUsage::GpuRead)]
    );
    let image = image.expect("an image");
    assert_eq!(
        image.shared_image().buffer_usage(),
        Some(BufferUsage::GpuRead)
    );
}

#[test]
fn does_not_reuse_shared_image_with_different_buffer_usage() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    // Define ImageInfo with initial buffer_usage.
    let mut image_info = info_with_buffer_usage(100, 100, rgba(), BufferUsage::GpuRead);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    // First image created with GPU_READ usage.
    let image1 = pool.get_image().expect("an image");
    assert_eq!(
        *fake.do_create_calls.borrow(),
        vec![(Size::new(100, 100), rgba(), BufferUsage::GpuRead)]
    );
    assert_eq!(
        image1.shared_image().buffer_usage(),
        Some(BufferUsage::GpuRead)
    );

    // Release the first image back to the pool. In C++ the moved-from
    // `scoped_refptr` is null, so `image1` is kept as an `Option`.
    let mut image1 = Some(image1);
    pool.release_image(image1.take().expect("the image was just created"));

    // Change buffer usage to GPU_READ_CPU_READ_WRITE.
    image_info.buffer_usage = Some(BufferUsage::GpuReadCpuReadWrite);
    pool.reconfigure(&image_info);

    // Second image created with GPU_READ_CPU_READ_WRITE usage. It should be a new
    // image.
    let image2 = pool.get_image().expect("an image");
    assert_eq!(
        *fake.do_create_calls.borrow(),
        vec![
            (Size::new(100, 100), rgba(), BufferUsage::GpuRead),
            (
                Size::new(100, 100),
                rgba(),
                BufferUsage::GpuReadCpuReadWrite
            ),
        ]
    );
    assert_eq!(
        image2.shared_image().buffer_usage(),
        Some(BufferUsage::GpuReadCpuReadWrite)
    );

    // Ensure the new image is different from the first one due to different
    // buffer usage.
    assert!(image1
        .as_ref()
        .is_none_or(|image1| !Rc::ptr_eq(image1, &image2)));
}

#[test]
fn reclaim_timer_started_on_release() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    let image = pool.get_image().expect("an image");
    pool.release_image(image);

    assert!(pool.is_reclaim_timer_running_for_testing());
}

#[test]
fn reclaim_timer_not_started_when_expiration_time_not_set() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    let image = pool.get_image().expect("an image");
    pool.release_image(image);

    assert!(!pool.is_reclaim_timer_running_for_testing());
}

#[test]
fn reclaim_timer_not_started_when_pool_is_empty() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    assert!(!pool.is_reclaim_timer_running_for_testing());
}

#[test]
fn unused_resources_reclaimed_after_expiration() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    let image1 = pool.get_image().expect("an image");
    pool.release_image(image1);
    assert_eq!(pool.pool_size_for_testing(), 1);

    // Advance time past the expiration time.
    queue.fast_forward_by(expiration + TimeDelta::from_secs(1));

    // Verify that the image is reclaimed.
    assert_eq!(pool.pool_size_for_testing(), 0);
}

#[test]
fn unused_resources_not_reclaimed_before_expiration() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    let image1 = pool.get_image().expect("an image");
    pool.release_image(image1);
    assert_eq!(pool.pool_size_for_testing(), 1);

    // Advance time to just before the expiration time.
    queue.fast_forward_by(expiration - TimeDelta::from_secs(1));

    // Verify that the image is not reclaimed.
    assert_eq!(pool.pool_size_for_testing(), 1);
}

#[test]
fn only_resources_older_than_expiration_are_reclaimed() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    let image1 = pool.get_image().expect("an image");
    pool.release_image(image1);

    // Advance time to half the expiration time.
    queue.fast_forward_by(TimeDelta::from_secs(15));

    let image2 = pool.get_image().expect("an image");
    pool.release_image(image2);

    // Advance time past the expiration time.
    queue.fast_forward_by(TimeDelta::from_secs(16));

    // Verify that only the first image is reclaimed.
    assert_eq!(pool.pool_size_for_testing(), 1);
}

#[test]
fn reclaim_timer_restarted_after_reclaiming() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(1920, 1080, rgba());
    let expiration = TimeDelta::from_secs(30);
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, Some(expiration));

    let image1 = pool.get_image().expect("an image");
    pool.release_image(image1);

    // Advance time past the expiration time.
    queue.fast_forward_by(expiration + TimeDelta::from_secs(1));

    // Verify that the image is reclaimed.
    assert_eq!(pool.pool_size_for_testing(), 0);

    let image2 = pool.get_image().expect("an image");
    pool.release_image(image2);
    assert_eq!(pool.pool_size_for_testing(), 1);

    assert!(pool.is_reclaim_timer_running_for_testing());
}

#[test]
fn different_pools_have_different_pool_ids() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let info1 = info(1920, 1080, rgba());
    let pool1 = create_pool::<ClientImage>(&queue, &fake, &info1, None, None);

    let info2 = info(200, 200, SinglePlaneFormat::BGRA_8888);
    let pool2 = create_pool::<ClientImage>(&queue, &fake, &info2, None, None);

    let image_from_first_pool = pool1.get_image().expect("an image");
    let image_from_second_pool = pool2.get_image().expect("an image");

    // Verify that pool IDs are different for images from different pools.
    assert_ne!(
        image_from_first_pool.pool_id_for_testing(),
        image_from_second_pool.pool_id_for_testing()
    );
}

/// Records the calls of a memory dump of the pool.
#[derive(Default)]
struct RecordingDump {
    /// `(dump_name, size_bytes)` of each allocator dump.
    scalars: Vec<(String, u64)>,
    /// The guids of the shared global allocator dumps.
    global_dumps: Vec<MemoryAllocatorDumpGuid>,
    /// `(source, target, importance)` of each ownership edge.
    edges: Vec<(MemoryAllocatorDumpGuid, MemoryAllocatorDumpGuid, i32)>,
}

impl ClientImageMemoryDump for RecordingDump {
    fn add_size_scalar(&mut self, dump_name: &str, size_bytes: u64) {
        self.scalars.push((dump_name.to_string(), size_bytes));
    }

    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid) {
        self.global_dumps.push(guid);
    }

    fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    ) {
        self.edges.push((source, target, importance));
    }
}

#[test]
fn on_memory_dump_names_each_pooled_image_and_its_size() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    // RGBA_8888 is four bytes a pixel.
    let image_info = info(100, 100, rgba());
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    let image = pool.get_image().expect("an image");
    pool.release_image(image);

    let mut dump = RecordingDump::default();
    pool.on_memory_dump(&mut dump, "parent");

    assert_eq!(dump.scalars.len(), 1);
    let (name, size) = &dump.scalars[0];
    assert!(
        name.starts_with("parent/shared_image_pool_"),
        "unexpected dump name {name}"
    );
    assert!(
        name.contains("/client_image_0x"),
        "unexpected dump name {name}"
    );
    assert_eq!(*size, 100 * 100 * 4);
    // The shared image links its dump to the image's dump, as the owner.
    assert_eq!(dump.global_dumps.len(), 1);
    assert_eq!(dump.edges.len(), 1);
    let (source, target, importance) = dump.edges[0];
    assert_eq!(source, MemoryAllocatorDumpGuid::from_name(name));
    assert_eq!(target, dump.global_dumps[0]);
    assert_eq!(importance, TracingImportance::ClientOwner as i32);
}

#[test]
#[should_panic(expected = "parent path")]
fn on_memory_dump_needs_a_parent_path() {
    let queue = TaskQueue::default();
    let fake = FakeSharedImageInterface::new();
    let image_info = info(100, 100, rgba());
    let pool = create_pool::<ClientImage>(&queue, &fake, &image_info, None, None);

    let image = pool.get_image().expect("an image");
    image.on_memory_dump(&mut RecordingDump::default(), "");
}
