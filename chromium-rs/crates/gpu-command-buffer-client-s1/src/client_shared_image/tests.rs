// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `client_shared_image`. Each test builds its own fakes, so the
//! tests do not depend on each other.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_viz_s1::shared_image_format::SinglePlaneFormat;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferType;

use super::features::{ENFORCE_PRODUCE_DAWN_BUFFER_USAGE, USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT};
use super::*;
use crate::mailbox::Mailbox;
use crate::shared_image_info::SharedImageInfo;
use crate::shared_image_usage::{
    SharedImageUsageSet, SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE, SHARED_IMAGE_USAGE_GLES2_READ,
    SHARED_IMAGE_USAGE_GLES2_WRITE, SHARED_IMAGE_USAGE_RASTER_READ,
    SHARED_IMAGE_USAGE_RASTER_WRITE, SHARED_IMAGE_USAGE_WEBGPU_READ,
    SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER, SHARED_IMAGE_USAGE_WEBGPU_WRITE,
    SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR,
};
use crate::sync_token::{CommandBufferId, SyncToken};
use crate::test_support::{
    new_call_log, FakeCall, TestContextSupport, TestGles2Interface, TestRasterInterface,
    TestSharedImageInterface, TestWebGpuInterface,
};
use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
use ui_gfx_s1::geometry::size::Size;

/// A feature list with automatic SyncToken management on or off.
fn features_with_auto(auto: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT, auto);
    features
}

/// A feature list with the Dawn buffer usage check on or off.
fn features_with_dawn_check(enforced: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&ENFORCE_PRODUCE_DAWN_BUFFER_USAGE, enforced);
    features
}

/// The info of a 64 by 64 RGBA image with `usage`.
fn info_with_usage(usage: SharedImageUsageSet) -> SharedImageInfo {
    SharedImageInfo::new_with_default_origin(
        SinglePlaneFormat::RGBA_8888,
        Size::new(64, 64),
        ui_gfx_s3::color_space::ColorSpace::create_srgb(),
        usage,
        "test",
        1,
    )
}

/// A token from a command buffer, with `count` as its release count.
fn token(command_buffer: u64, count: u64) -> SyncToken {
    SyncToken::new(
        CommandBufferNamespace::GPU_IO,
        CommandBufferId::from_unsafe_value(command_buffer),
        count,
    )
}

#[test]
fn empty_result_has_no_data() {
    let result = SharedImageExportResult::create_empty_result();
    assert!(!result.has_data());
    assert!(result.is_equal_for_testing_token(&SyncToken::default()));
}

#[test]
fn read_token_only_when_it_has_data() {
    let result = SharedImageExportResult::create_for_testing_read(&SyncToken::default());
    assert!(!result.has_data());
    let read = token(2, 5);
    let result = SharedImageExportResult::create_for_testing_read(&read);
    assert!(result.has_data());
    assert!(result.is_equal_for_testing_token(&read));
}

#[test]
fn debug_string_lists_write_then_reads() {
    let write = token(2, 3);
    let read = token(4, 7);
    let result = SharedImageExportResult::create_for_testing(&write, vec![read]);
    let text = result.to_debug_string();
    assert!(text.starts_with("write:"));
    assert!(text.contains("read:["));
    assert_eq!(
        SharedImageExportResult::create_empty_result().to_debug_string(),
        "empty"
    );
}

#[test]
fn create_for_testing_has_rgba_format_and_default_target() {
    let image = ClientSharedImage::create_for_testing();
    assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
    assert_eq!(image.size(), Size::new(64, 64));
    assert!(!image.is_software());
    assert!(!image.has_holder());
}

#[test]
fn create_software_for_testing_is_software() {
    let image = ClientSharedImage::create_software_for_testing();
    assert!(image.is_software());
}

#[test]
fn create_for_testing_usage_keeps_usage() {
    let image = ClientSharedImage::create_for_testing_usage(SharedImageUsageSet::from(
        SHARED_IMAGE_USAGE_RASTER_READ,
    ));
    assert!(image.usage().has(SHARED_IMAGE_USAGE_RASTER_READ));
}

#[test]
fn export_of_unowned_image_keeps_mailbox_and_size() {
    let image = ClientSharedImage::create_for_testing();
    let export = image.export(false);
    assert_eq!(export.mailbox(), image.mailbox());
    assert_eq!(export.metadata().size, Size::new(64, 64));
    assert!(export.read_sync_tokens().is_empty());
}

#[test]
fn unowned_import_round_trips_export() {
    let image = ClientSharedImage::create_for_testing();
    let factory = crate::test_support::TestMappableBufferFactory;
    let copy =
        ClientSharedImage::import_unowned(image.export(false), &factory, FeatureList::default());
    assert_eq!(copy.mailbox(), image.mailbox());
    assert_eq!(copy.get_texture_target(), image.get_texture_target());
}

#[test]
fn destroy_is_sent_when_owned_image_is_dropped() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let info = info_with_usage(SharedImageUsageSet::default());
    let image = sii.create_shared_image(&info);
    let mailbox = *image.mailbox();
    assert!(sii.check_shared_image_exists(&mailbox));
    drop(image);
    assert!(!sii.check_shared_image_exists(&mailbox));
    assert!(log
        .borrow()
        .iter()
        .any(|call| matches!(call, FakeCall::DestroySharedImage(_, m) if *m == mailbox)));
}

#[test]
fn destroy_uses_destruction_sync_token_in_manual_mode() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let image = sii.create_shared_image(&info_with_usage(SharedImageUsageSet::default()));
    let destruction = token(7, 9);
    image.update_destruction_sync_token(&destruction);
    drop(image);
    assert_eq!(sii.most_recent_destroy_tokens(), vec![destruction]);
}

#[test]
fn map_of_software_image_without_buffer_fails() {
    let image = ClientSharedImage::create_software_for_testing();
    assert!(image.map().is_none());
}

#[test]
fn map_of_shared_memory_image_gives_memory() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), log);
    let info = info_with_usage(SharedImageUsageSet::default());
    let image = sii.create_shared_image_with_usage(&info, BufferUsage::GpuRead);
    let image = image.expect("image is created");
    let mapping = image.map().expect("the buffer maps");
    assert!(mapping.is_shared_memory());
    let memory = mapping.get_memory_for_plane(0);
    assert!(!memory.is_empty());
}

#[test]
fn map_async_runs_callback_with_mapping() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), log);
    let info = info_with_usage(SharedImageUsageSet::default());
    let image = sii
        .create_shared_image_with_usage(&info, BufferUsage::GpuRead)
        .expect("image is created");
    let called = Rc::new(Cell::new(false));
    let called_in = Rc::clone(&called);
    image.map_async(Box::new(move |mapping| {
        assert!(mapping.is_some());
        called_in.set(true);
    }));
    assert!(called.get());
}

#[test]
fn gl_texture_waits_on_creation_token_and_deletes_texture() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let info = info_with_usage(SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_GLES2_WRITE);
    let image = sii.create_shared_image(&info);
    let gl = Rc::new(TestGles2Interface::new(Rc::clone(&log)));
    let creation = image.creation_sync_token();
    {
        let texture = image.create_gl_texture(gl.clone() as Rc<dyn GLES2Interface>);
        assert_eq!(gl.waited_sync_tokens(), vec![creation]);
        assert_eq!(texture.id(), 11);
    }
    assert!(log
        .borrow()
        .iter()
        .any(|call| matches!(call, FakeCall::DeleteTextures(ids) if ids == &vec![11])));
}

#[test]
fn gl_texture_access_returns_token_from_end() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let info = info_with_usage(SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_GLES2_WRITE);
    let image = sii.create_shared_image(&info);
    let gl = Rc::new(TestGles2Interface::new(Rc::clone(&log)));
    let texture = image.create_gl_texture(gl.clone() as Rc<dyn GLES2Interface>);
    let access = texture.begin_access(&SyncToken::default(), false);
    let returned = access.end_access();
    assert!(returned.has_data());
    assert!(log
        .borrow()
        .iter()
        .any(|call| matches!(call, FakeCall::BeginSharedImageAccessDirect(_, _))));
}

#[test]
fn concurrent_readers_are_allowed_on_one_image() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let info = info_with_usage(
        SHARED_IMAGE_USAGE_GLES2_READ
            | SHARED_IMAGE_USAGE_GLES2_WRITE
            | SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE,
    );
    let image = sii.create_shared_image(&info);
    let gl = Rc::new(TestGles2Interface::new(Rc::clone(&log)));
    // A texture allows one access at a time, so each reader has its own texture.
    let first_texture = image.create_gl_texture(gl.clone() as Rc<dyn GLES2Interface>);
    let second_texture = image.create_gl_texture(gl.clone() as Rc<dyn GLES2Interface>);
    let first = first_texture.begin_access(&SyncToken::default(), true);
    let second = second_texture.begin_access(&SyncToken::default(), true);
    let _ = first.end_access();
    let _ = second.end_access();
}

#[test]
fn raster_access_checks_usage_and_waits() {
    let image = ClientSharedImage::create_for_testing_usage(
        SHARED_IMAGE_USAGE_RASTER_READ | SHARED_IMAGE_USAGE_RASTER_WRITE,
    );
    let raster = Rc::new(TestRasterInterface::new());
    let access = image.begin_raster_access(raster.clone(), &token(2, 4), false);
    let end = access.end_access();
    assert!(end.has_data());
    assert_eq!(raster.waited_sync_tokens(), vec![token(2, 4)]);
}

#[test]
fn webgpu_texture_access_reserves_and_dissociates() {
    let log = new_call_log();
    let webgpu = Rc::new(TestWebGpuInterface::new(Rc::clone(&log)));
    let image = ClientSharedImage::create_for_testing_usage(
        SHARED_IMAGE_USAGE_WEBGPU_READ | SHARED_IMAGE_USAGE_WEBGPU_WRITE,
    );
    let desc = TextureDescriptor {
        usage: crate::interfaces::texture_usage::COPY_DST,
        view_formats: Vec::new(),
    };
    let access = image.begin_webgpu_texture_access(
        webgpu.clone(),
        &SyncToken::default(),
        crate::interfaces::WGPUDevice(1),
        &desc,
        0,
        MailboxFlags::default(),
    );
    let _ = access.end_access();
    let calls = log.borrow();
    assert!(calls
        .iter()
        .any(|c| matches!(c, FakeCall::WebGpu(s) if s.starts_with("reserve_texture"))));
    assert!(calls
        .iter()
        .any(|c| matches!(c, FakeCall::WebGpu(s) if s.starts_with("dissociate_mailbox "))));
}

#[test]
fn webgpu_buffer_access_requires_all_usages_when_enforced() {
    let log = new_call_log();
    let webgpu = Rc::new(TestWebGpuInterface::new(Rc::clone(&log)));
    let usage = SHARED_IMAGE_USAGE_WEBGPU_READ
        | SHARED_IMAGE_USAGE_WEBGPU_WRITE
        | SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER;
    let image = ClientSharedImage::create_for_testing_full(
        Mailbox::generate(&crate::test_support::CounterRandom::new(1)),
        &crate::test_support::metadata_for(SinglePlaneFormat::RGBA_8888, usage),
        SyncToken::default(),
        GL_TEXTURE_2D,
        false,
    );
    let desc = crate::interfaces::BufferDescriptor { usage: 0 };
    let access = image.begin_webgpu_buffer_access(
        webgpu.clone(),
        &SyncToken::default(),
        crate::interfaces::WGPUDevice(1),
        &desc,
        0,
        MailboxFlags::default(),
    );
    let token = access.end_access();
    assert!(token.has_data());
}

#[test]
#[should_panic]
fn webgpu_buffer_access_panics_without_shared_buffer_usage() {
    let log = new_call_log();
    let webgpu = Rc::new(TestWebGpuInterface::new(log));
    let image = ClientSharedImage::create_for_testing_usage(SharedImageUsageSet::from(
        SHARED_IMAGE_USAGE_WEBGPU_READ,
    ));
    let desc = crate::interfaces::BufferDescriptor { usage: 0 };
    let _ = image.begin_webgpu_buffer_access(
        webgpu,
        &SyncToken::default(),
        crate::interfaces::WGPUDevice(1),
        &desc,
        0,
        MailboxFlags::default(),
    );
}

#[test]
fn webnn_access_needs_webnn_usage() {
    let image = ClientSharedImage::create_for_testing_usage(SharedImageUsageSet::from(
        SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR,
    ));
    let mut called = false;
    image.begin_webnn_access(
        &mut |access, tokens| {
            called = true;
            // In manual mode the caller's token is passed on as it is.
            assert_eq!(tokens.len(), 1);
            let _ = access.end_access(SyncToken::default);
        },
        &SyncToken::default(),
    );
    assert!(called);
}

#[test]
fn manual_mode_export_result_keeps_read_token() {
    let image = ClientSharedImage::create_for_testing();
    let read = token(2, 3);
    let result = image.end_import(&read);
    assert!(result.is_equal_for_testing_token(&read));
}

#[test]
fn end_export_manual_returns_single_read_token() {
    let image = ClientSharedImage::create_for_testing();
    let read = token(2, 3);
    let returned = image.end_export(SharedImageExportResult::create_for_testing_read(&read));
    assert_eq!(returned, read);
}

#[test]
fn end_export_as_vector_drops_write_tokens_in_manual_mode() {
    let image = ClientSharedImage::create_for_testing();
    let result = SharedImageExportResult::create_for_testing(&token(2, 1), vec![token(3, 2)]);
    assert!(image.end_export_as_vector(result).is_empty());
}

#[test]
fn automatic_mode_collects_read_tokens_after_export() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(true), Rc::clone(&log));
    let image = sii.create_shared_image(&info_with_usage(SharedImageUsageSet::default()));
    image.end_display_compositor_access(&token(5, 6));
    let export = image.export(false);
    assert!(
        export
            .read_sync_tokens()
            .iter()
            .any(|t| t.release_count() == 6)
            || export.write_sync_token().release_count() == 6
    );
}

#[test]
fn copy_to_gpu_memory_buffer_forwards_tokens() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let image = sii.create_shared_image(&info_with_usage(SharedImageUsageSet::default()));
    let t = token(9, 1);
    image.copy_to_gpu_memory_buffer(&t);
    assert!(log
        .borrow()
        .iter()
        .any(|c| matches!(c, FakeCall::CopyToGpuMemoryBuffer(tokens, _) if tokens == &vec![t])));
}

#[test]
fn is_sync_token_signaled_checks_resource_token_in_manual_mode() {
    let image = ClientSharedImage::create_for_testing();
    let context = TestContextSupport::new();
    assert!(image.is_sync_token_signaled(&context, &token(2, 1)));
}

#[test]
fn signal_latest_sync_token_runs_callback_for_invalid_tokens() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let done = Rc::new(Cell::new(false));
    let done_in = Rc::clone(&done);
    let id = ClientSharedImage::signal_latest_sync_token_with_callback_id(
        &features_with_auto(false),
        &[],
        &[SyncToken::default()],
        Box::new(move || done_in.set(true)),
        sii.as_ref(),
        None,
        0,
    );
    assert_eq!(id, 0);
    assert!(done.get());
}

#[test]
fn signal_latest_sync_token_waits_for_newest_token() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), Rc::clone(&log));
    let done = Rc::new(Cell::new(false));
    let done_in = Rc::clone(&done);
    let id = ClientSharedImage::signal_latest_sync_token_with_callback_id(
        &features_with_auto(false),
        &[],
        &[token(2, 3), token(2, 8), token(2, 5)],
        Box::new(move || done_in.set(true)),
        sii.as_ref(),
        None,
        0,
    );
    assert_eq!(id, 8);
    sii.run_posted_callbacks();
    assert!(done.get());
}

#[test]
fn wait_sync_token_and_finish_waits_then_finishes() {
    let log = new_call_log();
    let gl = TestGles2Interface::new(Rc::clone(&log));
    let image = ClientSharedImage::create_for_testing();
    image.wait_sync_token_and_finish(&gl, &token(2, 2));
    assert_eq!(gl.waited_sync_tokens(), vec![token(2, 2)]);
    assert!(log.borrow().iter().any(|c| matches!(c, FakeCall::Finish)));
}

#[test]
fn texture_target_is_external_for_external_sampler_format() {
    let mut format = SinglePlaneFormat::RGBA_8888;
    format.set_prefers_external_sampler();
    let metadata = crate::test_support::metadata_for(format, SharedImageUsageSet::default());
    let image = ClientSharedImage::create_for_testing_full(
        Mailbox::generate(&crate::test_support::CounterRandom::new(7)),
        &metadata,
        SyncToken::default(),
        GL_TEXTURE_EXTERNAL_OES,
        false,
    );
    assert_eq!(image.get_texture_target(), GL_TEXTURE_EXTERNAL_OES);
}

#[test]
fn guid_for_tracing_is_stable_for_one_image() {
    let image = ClientSharedImage::create_for_testing();
    assert_eq!(image.get_guid_for_tracing(), image.get_guid_for_tracing());
}

#[test]
fn gmb_type_of_plain_image_is_empty() {
    let image = ClientSharedImage::create_for_testing();
    assert_eq!(
        image.get_gpu_memory_buffer_type(),
        GpuMemoryBufferType::EmptyBuffer
    );
}

#[test]
fn buffer_usage_is_kept_for_handle_images() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), log);
    let info = info_with_usage(SharedImageUsageSet::default());
    let handle = crate::test_support::create_gmb_handle(info.format, info.size);
    let image = sii.create_shared_image_with_handle(&info, BufferUsage::GpuRead, handle);
    assert_eq!(image.buffer_usage(), Some(BufferUsage::GpuRead));
}

#[test]
fn dawn_check_is_off_when_feature_disabled() {
    let log = new_call_log();
    let webgpu = Rc::new(TestWebGpuInterface::new(Rc::clone(&log)));
    let metadata = crate::test_support::metadata_for(
        SinglePlaneFormat::RGBA_8888,
        SharedImageUsageSet::from(SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER),
    );
    let exported = ExportedSharedImage::new(
        Mailbox::generate(&crate::test_support::CounterRandom::new(3)),
        metadata,
        SyncToken::default(),
        SyncToken::default(),
        Vec::new(),
        "dawn".to_string(),
        None,
        None,
        GL_TEXTURE_2D,
        false,
    );
    let factory = crate::test_support::TestMappableBufferFactory;
    let image =
        ClientSharedImage::import_unowned(exported, &factory, features_with_dawn_check(false));
    let desc = crate::interfaces::BufferDescriptor { usage: 0 };
    let access = image.begin_webgpu_buffer_access(
        webgpu,
        &SyncToken::default(),
        crate::interfaces::WGPUDevice(1),
        &desc,
        0,
        MailboxFlags::default(),
    );
    let _ = access.end_access();
}

#[test]
fn shared_memory_handle_image_has_shared_memory_type() {
    let log = new_call_log();
    let sii = TestSharedImageInterface::new(features_with_auto(false), log);
    let info = info_with_usage(SharedImageUsageSet::default());
    let image = sii
        .create_shared_image_with_usage(&info, BufferUsage::GpuRead)
        .expect("created");
    assert!(image.is_shared_memory_for_video_frame());
}

#[test]
fn fence_helper_creates_one_texture_per_image() {
    let log = new_call_log();
    let gl = Rc::new(TestGles2Interface::new(Rc::clone(&log)));
    let helper = SharedImageFenceHelper::new(gl.clone() as Rc<dyn GLES2Interface>);
    let image = ClientSharedImage::create_for_testing_usage(SharedImageUsageSet::from(
        SHARED_IMAGE_USAGE_GLES2_READ,
    ));
    let first = helper.get_texture(&image);
    let second = helper.get_texture(&image);
    assert!(Rc::ptr_eq(&first, &second));
}

#[test]
fn unused_textures_are_deleted_when_only_helper_holds_image() {
    let log = new_call_log();
    let gl = Rc::new(TestGles2Interface::new(Rc::clone(&log)));
    let helper = SharedImageFenceHelper::new(gl.clone() as Rc<dyn GLES2Interface>);
    {
        let image = ClientSharedImage::create_for_testing_usage(SharedImageUsageSet::from(
            SHARED_IMAGE_USAGE_GLES2_READ,
        ));
        // The texture is kept by the helper, and the local `image` goes away
        // here, so only the helper and the texture refer to the image.
        let _ = helper.get_texture(&image);
    }
    helper.delete_unused_textures();
    assert!(log
        .borrow()
        .iter()
        .any(|c| matches!(c, FakeCall::DeleteTextures(_))));
}

/// A task runner that keeps its tasks, so that a test runs them itself.
struct QueuedRunner {
    on_current_thread: bool,
    tasks: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl SingleThreadTaskRunner for QueuedRunner {
    fn belongs_to_current_thread(&self) -> bool {
        self.on_current_thread
    }
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push(task);
    }
}

#[test]
fn run_on_task_runner_posts_when_not_on_runner_thread() {
    let image = ClientSharedImage::create_for_testing();
    let runner = Rc::new(QueuedRunner {
        on_current_thread: false,
        tasks: std::cell::RefCell::new(Vec::new()),
    });
    let runner_for_image: Rc<dyn SingleThreadTaskRunner> = runner.clone();
    let ran = Rc::new(Cell::new(false));
    let ran_in = Rc::clone(&ran);
    let handle =
        crate::test_support::create_gmb_handle(SinglePlaneFormat::RGBA_8888, Size::new(1, 1));
    let region = chromium_base::shared_memory::UnsafeSharedMemoryRegion::default();
    image.run_on_task_runner(
        Box::new(move |_handle, _region, result_cb| result_cb(true)),
        handle,
        region,
        Box::new(move |ok| ran_in.set(ok)),
        &|| Some(Rc::clone(&runner_for_image)),
    );
    assert!(!ran.get(), "the callback waits for the runner");
    let tasks: Vec<Box<dyn FnOnce()>> = runner.tasks.borrow_mut().drain(..).collect();
    assert_eq!(tasks.len(), 1);
    for task in tasks {
        task();
    }
    assert!(ran.get());
}

#[test]
fn copy_native_gmb_without_interface_reports_failure() {
    let image = ClientSharedImage::create_for_testing();
    let result = Rc::new(Cell::new(true));
    let result_in = Rc::clone(&result);
    let handle =
        crate::test_support::create_gmb_handle(SinglePlaneFormat::RGBA_8888, Size::new(1, 1));
    let region = chromium_base::shared_memory::UnsafeSharedMemoryRegion::default();
    image.copy_native_gmb_to_shared_memory_async(
        handle,
        region,
        Box::new(move |ok| result_in.set(ok)),
    );
    assert!(!result.get());
}

#[test]
fn mailbox_of_created_image_is_not_zero() {
    let image = ClientSharedImage::create_for_testing();
    assert!(!image.mailbox().is_zero());
}

#[test]
fn metadata_keeps_debug_label() {
    let image = ClientSharedImage::create_for_testing();
    assert_eq!(image.debug_label(), "CSICreateForTesting");
}

#[test]
fn creation_token_is_empty_for_testing_image() {
    let image = ClientSharedImage::create_for_testing();
    assert!(!image.creation_sync_token().has_data());
}

#[test]
fn texture_target_of_unowned_image_is_2d() {
    let info = info_with_usage(SharedImageUsageSet::default());
    let image = ClientSharedImage::new_unowned(
        Mailbox::generate(&crate::test_support::CounterRandom::new(11)),
        &info,
        FeatureList::default(),
    );
    assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
}

#[test]
fn raster_interface_default_token_counts_from_one() {
    let raster = TestRasterInterface::new();
    let first = raster.gen_unverified_sync_token_chromium();
    assert_eq!(first.release_count(), 1);
}
