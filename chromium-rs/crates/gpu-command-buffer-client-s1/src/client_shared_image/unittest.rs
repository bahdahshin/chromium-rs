// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gpu/command_buffer/client/client_shared_image_unittest.cc`,
//! with their C++ names. The callbacks that the C++ fake posts to a task runner
//! are run by `run_posted_callbacks`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_mojom::gpu::ipc::common::constants::CommandBufferNamespace;
use components_viz_s1::shared_image_format::{
    MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
};
use third_party_api::skia::AlphaType;
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

use super::features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT;
use super::*;
use crate::gpu_memory_buffer_handle_info::GpuMemoryBufferHandleInfo;
use crate::shared_image_usage::SHARED_IMAGE_USAGE_DISPLAY_READ;
use crate::sync_token::CommandBufferId;
use crate::test_support::{
    create_gmb_handle, metadata_for, new_call_log, CallLog, FakeCall, TestContextSupport,
    TestGles2Interface, TestMappableBufferFactory, TestRasterInterface, TestSharedImageInterface,
};

const MULTI_PLANE_FORMATS_WITH_HARDWARE_GMBS: [SharedImageFormat; 4] = [
    MultiPlaneFormat::YV12,
    MultiPlaneFormat::NV12,
    MultiPlaneFormat::NV12A,
    MultiPlaneFormat::P010,
];

/// The feature list with automatic SyncToken management on or off.
fn auto(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT, enabled);
    features
}

fn default_usage() -> SharedImageUsageSet {
    SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_DISPLAY_READ
}

fn raster_read_write_usage() -> SharedImageUsageSet {
    SHARED_IMAGE_USAGE_RASTER_READ
        | SHARED_IMAGE_USAGE_RASTER_WRITE
        | SHARED_IMAGE_USAGE_DISPLAY_READ
}

/// `CreateSharedImageInfo(format, usage)`.
fn info(format: SharedImageFormat, usage: SharedImageUsageSet) -> SharedImageInfo {
    SharedImageInfo::from_metadata(&metadata_for(format, usage), "ClientSharedImageTest").unwrap()
}

fn default_info() -> SharedImageInfo {
    info(SinglePlaneFormat::RGBA_8888, default_usage())
}

/// `MakeSyncToken`.
fn make_sync_token(command_buffer_id: u64, release_count: u64, verified: bool) -> SyncToken {
    let mut token = SyncToken::new(
        CommandBufferNamespace::GPU_IO,
        CommandBufferId::from_unsafe_value(command_buffer_id),
        release_count,
    );
    if verified {
        token.set_verify_flush();
    }
    token
}

fn verified(mut token: SyncToken) -> SyncToken {
    token.set_verify_flush();
    token
}

fn new_sii(features: FeatureList) -> (Rc<TestSharedImageInterface>, CallLog) {
    let log = new_call_log();
    (TestSharedImageInterface::new(features, log.clone()), log)
}

/// A callback that sets a flag, and the flag.
fn flag_callback() -> (OnceClosure, Rc<Cell<bool>>) {
    let flag = Rc::new(Cell::new(false));
    let set = Rc::clone(&flag);
    (Box::new(move || set.set(true)), flag)
}

/// `testing::UnorderedElementsAre`.
#[track_caller]
fn assert_unordered(actual: &[SyncToken], expected: &[SyncToken]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} != {expected:?}");
    for token in expected {
        assert!(actual.contains(token), "{token:?} not in {actual:?}");
    }
}

fn do_access(image: &Rc<ClientSharedImage>, ri: &Rc<TestRasterInterface>, readonly: bool) {
    let interface: Rc<dyn InterfaceBase> = Rc::clone(ri) as _;
    image
        .begin_raster_access(interface, &SyncToken::default(), readonly)
        .end_access();
}

fn raster(command_buffer_id: u64) -> Rc<TestRasterInterface> {
    let ri = TestRasterInterface::new();
    ri.set_command_buffer_id(command_buffer_id);
    Rc::new(ri)
}

#[track_caller]
fn check_state(image: &ClientSharedImage, mailbox: &Mailbox) {
    assert_eq!(image.mailbox(), mailbox);
    assert_eq!(image.format(), SinglePlaneFormat::RGBA_8888);
    assert_eq!(image.size(), Size::new(256, 256));
    assert_eq!(image.usage(), default_usage());
    assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
}

#[test]
fn import_unowned() {
    let mailbox = Mailbox::generate(&TESTING_RANDOM);
    let exported = ExportedSharedImage::new(
        mailbox,
        metadata_for(SinglePlaneFormat::RGBA_8888, default_usage()),
        SyncToken::default(),
        SyncToken::default(),
        Vec::new(),
        "ClientSharedImageTest".to_string(),
        None,
        None,
        GL_TEXTURE_2D,
        false,
    );
    let image = ClientSharedImage::import_unowned(
        exported,
        &TestMappableBufferFactory,
        FeatureList::default(),
    );
    check_state(&image, &mailbox);
    assert!(!image.has_holder());
}

#[test]
#[should_panic(expected = "NOTREACHED")]
fn create_mappable_buffer_from_handle_empty_buffer() {
    let (sii, _) = new_sii(FeatureList::default());
    let mut handle = GpuMemoryBufferHandle::default();
    handle.r#type = GpuMemoryBufferType::EmptyBuffer;
    ClientSharedImage::from_handle_info(
        Mailbox::generate(&TESTING_RANDOM),
        &default_info(),
        SyncToken::default(),
        GpuMemoryBufferHandleInfo::new(handle, BufferUsage::GpuRead),
        sii.holder(),
        &TestMappableBufferFactory,
        FeatureList::default(),
    );
}

#[test]
fn create_via_shared_image_interface() {
    let (sii, _) = new_sii(FeatureList::default());
    let image = sii.create_shared_image(&default_info());
    assert!(image.has_holder());
    assert!(!image.mailbox().is_zero());
    check_state(&image, &image.mailbox().clone());
}

#[test]
fn backing_was_externally_updated_forwards_to_sii() {
    let (sii, _) = new_sii(FeatureList::default());
    let image = sii.create_shared_image(&default_info());
    assert_eq!(sii.num_update_shared_image_no_fence_calls(), 0);
    image.backing_was_externally_updated(&SyncToken::default());
    assert_eq!(sii.num_update_shared_image_no_fence_calls(), 1);
}

#[test]
fn backing_was_externally_updated_after_loss_of_sii() {
    let (sii, _) = new_sii(FeatureList::default());
    let image = sii.create_shared_image(&default_info());
    drop(sii);
    image.backing_was_externally_updated(&SyncToken::default());

    // The same without the strong reference: the interface is really gone.
    let mut features = FeatureList::default();
    features.set_enabled(&features::USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE, false);
    let (sii, log) = new_sii(features);
    let image = sii.create_shared_image(&default_info());
    drop(sii);
    assert!(!image
        .backing_was_externally_updated(&SyncToken::default())
        .has_data());
    assert!(log.borrow().is_empty());
    // An export then has no creation token, because it cannot be verified.
    assert!(!image.export(false).creation_sync_token.has_data());
}

#[test]
fn export_and_import() {
    let (sii, _) = new_sii(FeatureList::default());
    let image = sii.create_shared_image(&default_info());
    let exported = image.export(false);
    // The creation token of an export is verified.
    assert!(exported.creation_sync_token.has_data());
    assert!(exported.creation_sync_token.verified_flush());
    let imported = ClientSharedImage::import_unowned(
        exported,
        &TestMappableBufferFactory,
        FeatureList::default(),
    );
    check_state(&imported, image.mailbox());
}

#[test]
fn make_unowned() {
    let (sii, _) = new_sii(FeatureList::default());
    let image = sii.create_shared_image(&default_info());
    let unowned = image.make_unowned(&TestMappableBufferFactory);
    check_state(&unowned, image.mailbox());
    assert!(!unowned.has_holder());
}

#[test]
fn get_texture_target_single_plane_formats_no_native_buffer() {
    let (sii, _) = new_sii(FeatureList::default());
    for format in SinglePlaneFormat::ALL {
        let image = sii.create_shared_image(&info(format, default_usage()));
        assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
    }
}

#[test]
fn get_texture_target_single_plane_formats_client_native_buffer() {
    let (sii, _) = new_sii(FeatureList::default());
    sii.emulate_client_provided_native_buffer();
    for format in SinglePlaneFormat::ALL {
        let image = sii.create_shared_image(&info(format, default_usage()));
        assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
    }
}

#[test]
fn get_texture_target_multiplanar_formats() {
    let (sii, _) = new_sii(FeatureList::default());
    for format in MULTI_PLANE_FORMATS_WITH_HARDWARE_GMBS {
        let image = sii.create_shared_image(&info(format, default_usage()));
        assert_eq!(image.get_texture_target(), GL_TEXTURE_2D);
    }
}

#[test]
fn get_texture_target_multiplanar_formats_with_external_sampling() {
    let (sii, _) = new_sii(FeatureList::default());
    sii.emulate_client_provided_native_buffer();
    for mut format in MULTI_PLANE_FORMATS_WITH_HARDWARE_GMBS {
        format.set_prefers_external_sampler();
        let image = sii.create_shared_image(&info(format, default_usage()));
        assert_eq!(image.get_texture_target(), GL_TEXTURE_EXTERNAL_OES);
    }
}

#[test]
fn multiplanar_format_with_external_sampler_shared_memory_handle() {
    let (sii, _) = new_sii(FeatureList::default());
    let mut format = MultiPlaneFormat::NV12;
    format.set_prefers_external_sampler();
    let size = Size::new(100, 100);
    let info = SharedImageInfo::new_with_default_origin(
        format,
        size,
        ColorSpace::default(),
        default_usage(),
        "TestClearExternalSamplerHandle",
        1,
    );
    assert_eq!(info.surface_origin, SurfaceOrigin::TopLeft);
    assert_eq!(info.alpha_type, AlphaType::Premul);
    let image = sii.create_shared_image_with_handle(
        &info,
        BufferUsage::GpuRead,
        create_gmb_handle(format, size),
    );
    assert!(!image.format().prefers_external_sampler());
    assert_eq!(image.alpha_type(), AlphaType::Unpremul);
}

#[test]
fn automatic_sync_token_management_deprecate_input_and_output_sync_tokens() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&default_info());
    let dummy = make_sync_token(123, 456, false);
    assert!(!image.backing_was_externally_updated(&dummy).has_data());
    let result = image.end_import(&dummy);
    assert!(!image.end_export(result).has_data());
    let result = image.end_import_all(&[dummy]);
    assert!(image.end_export_as_vector(result).is_empty());
}

#[test]
fn automatic_sync_token_management_end_display_compositor_access() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&default_info());
    let compositor_token = make_sync_token(789, 101, false);
    image.end_display_compositor_access(&compositor_token);
    let result = image.end_import(&SyncToken::default());
    assert!(
        result.is_equal_for_testing(&SharedImageExportResult::create_for_testing(
            &verified(image.creation_sync_token()),
            vec![verified(compositor_token)],
        ))
    );
}

#[test]
fn automatic_sync_token_management_sync_token_update() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&default_info());
    for release_count in [100, 200, 150] {
        image.end_export(SharedImageExportResult::create_for_testing_read(
            &make_sync_token(42, release_count, false),
        ));
    }
    let result = image.end_import(&SyncToken::default());
    assert!(result.has_data());
    assert!(
        result.is_equal_for_testing(&SharedImageExportResult::create_for_testing(
            &verified(image.creation_sync_token()),
            vec![make_sync_token(42, 200, true)],
        ))
    );
}

#[test]
fn signal_latest_sync_token_with_callback_id() {
    let features = auto(false);
    let (sii, _) = new_sii(features.clone());
    let image = sii.create_shared_image(&default_info());
    let token = make_sync_token(42, 100, false);
    let signal = |token: SyncToken, callback: OnceClosure, pending: u64| {
        ClientSharedImage::signal_latest_sync_token_with_callback_id(
            &features,
            &[Rc::clone(&image)],
            &[token],
            callback,
            sii.as_ref(),
            None,
            pending,
        )
    };

    // Without a valid token the callback runs now.
    let (callback, called) = flag_callback();
    assert_eq!(signal(SyncToken::default(), callback, 0), 0);
    assert!(called.get());

    // The pending callback has the same ID, so this one is not run.
    let (callback, called) = flag_callback();
    assert_eq!(signal(token, callback, 100), 100);
    sii.run_posted_callbacks();
    assert!(!called.get());

    let (callback, called) = flag_callback();
    assert_eq!(signal(token, callback, 0), 100);
    assert!(!called.get());
    sii.run_posted_callbacks();
    assert!(called.get());
}

#[test]
fn signal_latest_sync_token_with_callback_id_automatic_sync_token_management() {
    let features = auto(true);
    let (sii, _) = new_sii(features.clone());
    let image = sii.create_shared_image(&default_info());
    let token = make_sync_token(42, 250, false);
    image.end_export(SharedImageExportResult::create_for_testing_read(&token));
    let context_support = TestContextSupport::new();
    context_support.set_sync_point_client_id(token.get_client_id());
    let (callback, called) = flag_callback();
    let id = ClientSharedImage::signal_latest_sync_token_with_callback_id(
        &features,
        &[image],
        &[],
        callback,
        sii.as_ref(),
        Some(&context_support),
        0,
    );
    assert_eq!(id, 250);
    assert!(!called.get());
    sii.run_posted_callbacks();
    assert!(called.get());
}

#[test]
fn signal_latest_sync_token_batch_automatic_sync_token_management() {
    let features = auto(true);
    let (sii, log) = new_sii(features.clone());
    let image1 = sii.create_shared_image(&default_info());
    let image2 = sii.create_shared_image(&default_info());
    image1.end_export(SharedImageExportResult::create_for_testing_read(
        &make_sync_token(10, 100, false),
    ));
    image2.end_export(SharedImageExportResult::create_for_testing_read(
        &make_sync_token(20, 200, false),
    ));
    let (callback, called) = flag_callback();
    ClientSharedImage::signal_latest_sync_token(
        &features,
        &[image1, image2],
        Vec::new(),
        callback,
        sii.as_ref(),
    );
    assert!(!called.get());
    sii.run_posted_callbacks();
    assert!(called.get());

    // Without images there is nothing to wait on. The given tokens are ignored
    // in automatic mode, also when the list of images is empty.
    log.borrow_mut().clear();
    let (callback, called) = flag_callback();
    ClientSharedImage::signal_latest_sync_token(
        &features,
        &[],
        vec![make_sync_token(10, 100, false)],
        callback,
        sii.as_ref(),
    );
    assert!(called.get());
    assert!(log.borrow().is_empty());
}

#[test]
fn destroy_shared_image_automatic_sync_token_management() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&default_info());
    let creation_token = image.creation_sync_token();
    let token1 = make_sync_token(10, 100, false);
    image.end_export(SharedImageExportResult::create_for_testing_read(&token1));
    // The destruction token is not used in automatic mode.
    image.update_destruction_sync_token(&make_sync_token(20, 200, false));
    image.update_destruction_sync_token(&SyncToken::default());
    drop(image);
    assert_unordered(&sii.most_recent_destroy_tokens(), &[creation_token, token1]);
}

fn fence_info() -> SharedImageInfo {
    info(
        SinglePlaneFormat::RGBA_8888,
        SHARED_IMAGE_USAGE_GLES2_READ | SHARED_IMAGE_USAGE_WEBGPU_WRITE,
    )
}

#[test]
fn create_gpu_fence_for_sync_tokens_waits_for_writes() {
    let features = auto(false);
    let (sii, _) = new_sii(features.clone());
    let images = vec![
        sii.create_shared_image(&fence_info()),
        sii.create_shared_image(&fence_info()),
    ];
    let token = make_sync_token(42, 100, false);
    let gl_log = new_call_log();
    let fence_helper =
        SharedImageFenceHelper::new(Rc::new(TestGles2Interface::new(gl_log.clone())));
    ClientSharedImage::create_gpu_fence_for_sync_tokens(
        &features,
        images.clone(),
        vec![token],
        &fence_helper,
        &TestContextSupport::new(),
        Box::new(|_| {}),
    );
    let mut expected = vec![FakeCall::WaitSyncToken(token)];
    for (image, texture) in images.iter().zip(11..) {
        expected.extend([
            FakeCall::WaitSyncToken(image.creation_sync_token()),
            FakeCall::CreateAndTexStorage2D(*image.mailbox(), texture),
            FakeCall::WaitSyncToken(SyncToken::default()),
            FakeCall::BeginSharedImageAccessDirect(
                texture,
                GL_SHARED_IMAGE_ACCESS_MODE_READ_CHROMIUM,
            ),
            FakeCall::EndSharedImageAccessDirect(texture),
        ]);
    }
    expected.extend([FakeCall::CreateGpuFence(1), FakeCall::DestroyGpuFence(1)]);
    assert_eq!(*gl_log.borrow(), expected);
}

#[test]
fn create_gpu_fence_for_sync_tokens_reuses_textures() {
    let features = FeatureList::default();
    let (sii, _) = new_sii(features.clone());
    let image1 = sii.create_shared_image(&fence_info());
    let image2 = sii.create_shared_image(&fence_info());
    let mailbox1 = *image1.mailbox();
    let log = new_call_log();
    let fence_helper = SharedImageFenceHelper::new(Rc::new(TestGles2Interface::new(log.clone())));
    let create_fence = |image: Rc<ClientSharedImage>| {
        ClientSharedImage::create_gpu_fence_for_sync_tokens(
            &features,
            vec![image],
            Vec::new(),
            &fence_helper,
            &TestContextSupport::new(),
            Box::new(|_| {}),
        );
    };
    let count = |call: &FakeCall| log.borrow().iter().filter(|c| *c == call).count();
    let deleted = || -> Vec<Vec<u32>> {
        log.borrow()
            .iter()
            .filter_map(|call| match call {
                FakeCall::DeleteTextures(ids) => Some(ids.clone()),
                _ => None,
            })
            .collect()
    };

    for image in [&image1, &image2, &image1, &image2] {
        create_fence(Rc::clone(image));
    }
    for (image, texture) in [(&image1, 11), (&image2, 12)] {
        assert_eq!(
            count(&FakeCall::CreateAndTexStorage2D(*image.mailbox(), texture)),
            1
        );
        assert_eq!(
            count(&FakeCall::BeginSharedImageAccessDirect(
                texture,
                GL_SHARED_IMAGE_ACCESS_MODE_READ_CHROMIUM
            )),
            2
        );
    }
    assert!(deleted().is_empty());

    // The helper keeps the image until the next fence.
    drop(image1);
    assert!(sii.check_shared_image_exists(&mailbox1));
    let image3 = sii.create_shared_image(&fence_info());
    let mailbox3 = *image3.mailbox();
    create_fence(image3);
    assert_eq!(count(&FakeCall::CreateAndTexStorage2D(mailbox3, 13)), 1);
    assert_eq!(deleted(), [[11]]);
    assert!(!sii.check_shared_image_exists(&mailbox1));

    // Dropping the helper deletes the other textures.
    drop(fence_helper);
    let mut rest = deleted();
    rest.sort();
    assert_eq!(rest, [[11], [12], [13]]);
}

#[test]
fn automatic_sync_token_management_separate_read_and_write_sync_tokens() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&info(
        SinglePlaneFormat::RGBA_8888,
        raster_read_write_usage(),
    ));
    let creation_token = image.creation_sync_token();
    let (reader1, reader2, writer) = (raster(10), raster(20), raster(30));
    let token = |id, count| make_sync_token(id, count, false);

    // Readers wait on the creation token only.
    do_access(&image, &reader1, true);
    assert_unordered(&reader1.waited_sync_tokens(), &[creation_token]);
    do_access(&image, &reader2, true);
    assert_unordered(&reader2.waited_sync_tokens(), &[creation_token]);

    // A writer waits on all of them.
    do_access(&image, &writer, false);
    assert_unordered(
        &writer.waited_sync_tokens(),
        &[creation_token, token(10, 1), token(20, 1)],
    );

    writer.clear_waited_sync_tokens();
    do_access(&image, &writer, true);
    assert_unordered(&writer.waited_sync_tokens(), &[token(30, 1)]);

    reader1.clear_waited_sync_tokens();
    do_access(&image, &reader1, true);
    assert_unordered(&reader1.waited_sync_tokens(), &[token(30, 1)]);

    // The write token is covered by the read token of the same sequence.
    reader1.clear_waited_sync_tokens();
    do_access(&image, &reader1, false);
    assert_unordered(&reader1.waited_sync_tokens(), &[token(10, 2), token(30, 2)]);
}

#[test]
fn automatic_sync_token_management_create_gl_texture_waits_on_creation_sync_token() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&info(
        SinglePlaneFormat::RGBA_8888,
        SHARED_IMAGE_USAGE_RASTER_WRITE | SHARED_IMAGE_USAGE_GLES2_READ,
    ));
    let creation_token = image.creation_sync_token();
    assert!(creation_token.has_data());
    do_access(&image, &raster(30), false);
    let gl = Rc::new(TestGles2Interface::new(new_call_log()));
    let texture = image.create_gl_texture(Rc::clone(&gl) as Rc<dyn GLES2Interface>);
    assert_eq!(gl.waited_sync_tokens(), [creation_token]);
    gl.clear_waited_sync_tokens();
    texture
        .begin_access(&SyncToken::default(), true)
        .end_access();
    assert_eq!(gl.waited_sync_tokens(), [make_sync_token(30, 1, false)]);
}

#[test]
fn automatic_sync_token_management_backing_was_externally_updated_replaces_tokens() {
    let (sii, _) = new_sii(auto(true));
    let image = sii.create_shared_image(&info(
        SinglePlaneFormat::RGBA_8888,
        raster_read_write_usage(),
    ));
    image.end_display_compositor_access(&make_sync_token(789, 101, false));
    image.backing_was_externally_updated(&SyncToken::default());
    let update_token1 = sii.most_recent_generated_token();
    let reader = Rc::new(TestRasterInterface::new());
    do_access(&image, &reader, true);
    assert_eq!(reader.waited_sync_tokens(), [update_token1]);

    image.end_display_compositor_access(&make_sync_token(789, 102, false));
    image.backing_was_externally_updated_with_fence(None);
    let update_token2 = sii.most_recent_generated_token();
    drop(image);
    assert_eq!(sii.most_recent_destroy_tokens(), [update_token2]);
}

#[test]
fn automatic_sync_token_management_import_export_read_and_write() {
    let (sii, _) = new_sii(auto(true));
    let owner = sii.create_shared_image(&info(
        SinglePlaneFormat::RGBA_8888,
        raster_read_write_usage(),
    ));
    let creation_token = verified(owner.creation_sync_token());
    let import = |exported| {
        ClientSharedImage::import_unowned(exported, &TestMappableBufferFactory, auto(true))
    };
    let token = |id| make_sync_token(id, 1, true);
    let (concurrent_read, importer_read, owner_read) = (token(10), token(20), token(30));
    let (write_token, post_write_read) = (token(40), token(50));

    // A read by an importer, with another read of the owner after the export.
    let read_importer = import(owner.export(false));
    owner.end_display_compositor_access(&concurrent_read);
    let read_ri = raster(20);
    do_access(&read_importer, &read_ri, true);
    assert_eq!(read_ri.waited_sync_tokens(), [creation_token]);
    let read_result = read_importer.end_import(&SyncToken::default());
    assert!(
        read_result.is_equal_for_testing(&SharedImageExportResult::create_for_testing(
            &SyncToken::default(),
            vec![importer_read],
        ))
    );
    owner.end_export(read_result);

    let owner_ri = raster(30);
    do_access(&owner, &owner_ri, true);
    assert_eq!(owner_ri.waited_sync_tokens(), [creation_token]);

    // A write by an importer waits on everything before it.
    let write_importer = import(owner.export(false));
    let write_ri = raster(40);
    do_access(&write_importer, &write_ri, false);
    assert_unordered(
        &write_ri.waited_sync_tokens(),
        &[creation_token, concurrent_read, importer_read, owner_read],
    );
    do_access(&write_importer, &raster(50), true);
    let write_result = write_importer.end_import(&SyncToken::default());
    assert!(
        write_result.is_equal_for_testing(&SharedImageExportResult::create_for_testing(
            &write_token,
            vec![post_write_read],
        ))
    );
    owner.end_export(write_result);

    owner_ri.clear_waited_sync_tokens();
    do_access(&owner, &owner_ri, true);
    assert_eq!(owner_ri.waited_sync_tokens(), [write_token]);
    drop(owner);
    assert_unordered(
        &sii.most_recent_destroy_tokens(),
        &[write_token, post_write_read, make_sync_token(30, 2, false)],
    );
}

#[test]
fn manual_sync_token_management_end_import_and_end_export() {
    let (sii, _) = new_sii(auto(false));
    let image = sii.create_shared_image(&default_info());
    let token1 = make_sync_token(10, 100, true);
    let token2 = make_sync_token(20, 200, true);
    let result = image.end_import_all(&[SyncToken::default(), token1, token2]);
    assert_eq!(image.end_export_as_vector(result), [token1, token2]);
    assert_eq!(image.end_export(image.end_import(&token1)), token1);
    assert!(!image
        .end_export(image.end_import(&SyncToken::default()))
        .has_data());
    let result =
        |write: &SyncToken, reads| SharedImageExportResult::create_for_testing(write, reads);
    assert!(!image.end_export(result(&token1, vec![token2])).has_data());
    assert!(!image
        .end_export(result(&SyncToken::default(), vec![token1, token2]))
        .has_data());
    assert!(image
        .end_export_as_vector(result(&token1, vec![token2]))
        .is_empty());
}

/// Not in the C++ tests: `WrapCallbackWithDefaultInvokeIfNotRun`.
#[test]
fn copy_callback_that_is_dropped_gets_false() {
    let result = Rc::new(Cell::new(None));
    let set = Rc::clone(&result);
    drop(FalseIfNotRun(Some(Box::new(move |success| {
        set.set(Some(success));
    }))));
    assert_eq!(result.get(), Some(false));
}
