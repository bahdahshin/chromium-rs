// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::ClientSharedImage` and its helper types.
//! From `gpu/command_buffer/client/client_shared_image.h` and `.cc`.
//!
//! The class is reference counted with `Rc`. Its state is in `RefCell`s, and no
//! borrow of that state is held while an interface or a callback is called.
//! Each object that uses an interface holds it as an `Rc<dyn ...>`.
//!
//! Behaviour that depends on a Chromium feature takes the feature from the
//! `FeatureList` that the image was created with, not from a global.

use std::cell::{Cell, RefCell, RefMut};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use components_viz_s1::shared_image_format::SharedImageFormat;
use components_viz_s1::shared_image_format_utils::{
    shared_memory_row_size_for_shared_image_format, to_closest_sk_color_type,
    SkColorType as VizSkColorType,
};
use third_party_api::skia::{AlphaType, ColorType};
use ui_gfx_codec_s1::skia::{SkAlphaType, SkColorType, SkImageInfo, SkPixmap};
use ui_gfx_s1::buffer_types::BufferUsage;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::surface_origin::SurfaceOrigin;
use ui_gfx_s2::gpu_fence::GpuFence;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};

use crate::gpu_memory_buffer_handle_info::GpuMemoryBufferHandleInfo;
use crate::interfaces::SingleThreadTaskRunner;
use crate::interfaces::{
    texture_usage, BufferDescriptor, ContextSupport, GLES2Interface, InterfaceBase, MailboxFlags,
    MappableBufferFactory, OnceClosure, SharedImageInterface, SharedImageInterfaceHolder,
    TextureDescriptor, WGPUBuffer, WGPUDevice, WGPUTexture, WebGPUInterface,
    WritableSharedMemoryMapping,
};
use crate::mailbox::Mailbox;
use crate::mappable_buffer::CopyNativeBufferToShMemCallback;
use crate::mappable_buffer::MappableBuffer;
use crate::shared_image_info::{SharedImageInfo, SharedImageMetadata};
use crate::shared_image_trace_utils::{
    get_shared_image_guid_for_tracing, MemoryAllocatorDumpGuid, ProcessMemoryDump,
};
use crate::shared_image_usage::{
    SharedImageUsageSet, SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE, SHARED_IMAGE_USAGE_GLES2_READ,
    SHARED_IMAGE_USAGE_GLES2_WRITE, SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE,
    SHARED_IMAGE_USAGE_RASTER_READ, SHARED_IMAGE_USAGE_RASTER_WRITE,
    SHARED_IMAGE_USAGE_WEBGPU_READ, SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER,
    SHARED_IMAGE_USAGE_WEBGPU_WRITE, SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR,
};
use crate::sync_token::{SyncPointClientId, SyncToken};

/// `gfx::GpuMemoryBufferType` values that `ClientSharedImage` checks against.
type BufferType = GpuMemoryBufferType;

/// `GL_TEXTURE_2D`.
const GL_TEXTURE_2D: u32 = 0x0DE1;
/// `GL_TEXTURE_EXTERNAL_OES`.
const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
/// `GL_SHARED_IMAGE_ACCESS_MODE_READ_CHROMIUM`.
const GL_SHARED_IMAGE_ACCESS_MODE_READ_CHROMIUM: u32 = 0x8AF6;
/// `GL_SHARED_IMAGE_ACCESS_MODE_READWRITE_CHROMIUM`.
const GL_SHARED_IMAGE_ACCESS_MODE_READWRITE_CHROMIUM: u32 = 0x8AF7;

/// The features that `ClientSharedImage` reads. From
/// `gpu/config/gpu_finch_features.cc`, in the `features` namespace.
pub mod features {
    use chromium_base::feature::Feature;

    /// `kUseStrongRefToSharedImageInterface`: the image keeps its
    /// SharedImageInterface alive.
    pub const USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE: Feature = Feature {
        name: "UseStrongRefToSharedImageInterface",
        enabled_by_default: true,
    };

    /// `kUseAutomaticSyncTokenManagement`: the image tracks its SyncTokens.
    pub const USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT: Feature = Feature {
        name: "UseAutomaticSyncTokenManagement",
        enabled_by_default: false,
    };

    /// `kEnforceProduceDawnBufferUsage`: a WebGPU buffer needs all three usages.
    pub const ENFORCE_PRODUCE_DAWN_BUFFER_USAGE: Feature = Feature {
        name: "EnforceProduceDawnBufferUsage",
        enabled_by_default: true,
    };
}

/// `base::OnceCallback<void(std::unique_ptr<gfx::GpuFence>)>`.
pub type GpuFenceCallback = Box<dyn FnOnce(Option<Box<GpuFence>>)>;

/// The callback of `MapAsync`: `base::OnceCallback<void(std::unique_ptr<ScopedMapping>)>`.
pub type MapCallback = Box<dyn FnOnce(Option<ScopedMapping>)>;

/// `ClientSharedImage::AsyncMapInvokedCallback`: a `RepeatingCallback` that
/// gets the completion callback of each `MapAsync` call.
pub type AsyncMapInvokedCallback = Rc<dyn Fn(Box<dyn FnOnce(bool)>)>;

/// A mappable buffer that `ScopedMapping`s and the image share.
pub type SharedMappableBuffer = Rc<RefCell<Box<dyn MappableBuffer>>>;

/// `gpu::SharedImageExportResult`: the sync tokens of an export. One token
/// is for the write, and any number are for reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedImageExportResult {
    write_sync_token: SyncToken,
    read_sync_tokens: Vec<SyncToken>,
}

impl SharedImageExportResult {
    /// The private constructor of the C++ class.
    pub(crate) fn new(write_sync_token: SyncToken, read_sync_tokens: Vec<SyncToken>) -> Self {
        Self {
            write_sync_token,
            read_sync_tokens,
        }
    }

    /// `SharedImageExportResult::CreateEmptyResult`.
    pub fn create_empty_result() -> Self {
        Self::default()
    }

    /// `SharedImageExportResult::CreateForTesting(read_sync_token)`: one read
    /// token, if it has data.
    pub fn create_for_testing_read(read_sync_token: &SyncToken) -> Self {
        let reads = if read_sync_token.has_data() {
            vec![*read_sync_token]
        } else {
            Vec::new()
        };
        Self::new(SyncToken::default(), reads)
    }

    /// `SharedImageExportResult::CreateForTesting(write, reads)`.
    pub fn create_for_testing(
        write_sync_token: &SyncToken,
        read_sync_tokens: Vec<SyncToken>,
    ) -> Self {
        Self::new(*write_sync_token, read_sync_tokens)
    }

    /// `SharedImageExportResult::IsEqualForTesting(sync_token)`. An empty token
    /// is equal to a result without data. Otherwise the result must have only
    /// one read token, which is the same.
    pub fn is_equal_for_testing_token(&self, sync_token: &SyncToken) -> bool {
        if !sync_token.has_data() {
            return !self.has_data();
        }
        !self.write_sync_token.has_data()
            && self.read_sync_tokens.len() == 1
            && self.read_sync_tokens.first() == Some(sync_token)
    }

    /// `SharedImageExportResult::IsEqualForTesting(other)`: the write tokens and
    /// the read token lists are equal.
    pub fn is_equal_for_testing(&self, other_result: &SharedImageExportResult) -> bool {
        self.write_sync_token == other_result.write_sync_token
            && self.read_sync_tokens == other_result.read_sync_tokens
    }

    /// `SharedImageExportResult::HasData`: the write token or a read token has
    /// data.
    pub fn has_data(&self) -> bool {
        self.write_sync_token.has_data()
            || self.read_sync_tokens.iter().any(|token| token.has_data())
    }

    /// `SharedImageExportResult::ToDebugString`: `write:<token>` and
    /// `read:[<tokens>]`, joined by commas. An empty result is `empty`.
    pub fn to_debug_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.write_sync_token.has_data() {
            parts.push(format!("write:{}", self.write_sync_token));
        }
        if !self.read_sync_tokens.is_empty() {
            let reads: Vec<String> = self
                .read_sync_tokens
                .iter()
                .map(|token| token.to_string())
                .collect();
            let mut text = String::from("read:[");
            text.push_str(&reads.join(","));
            text.push(']');
            parts.push(text);
        }
        if parts.is_empty() {
            "empty".to_string()
        } else {
            parts.join(",")
        }
    }
}

/// `gpu::ExportedSharedImage`: what another client or thread needs to import a
/// SharedImage.
pub struct ExportedSharedImage {
    mailbox: Mailbox,
    metadata: SharedImageMetadata,
    creation_sync_token: SyncToken,
    write_sync_token: SyncToken,
    read_sync_tokens: Vec<SyncToken>,
    debug_label: String,
    buffer_handle: Option<GpuMemoryBufferHandle>,
    buffer_usage: Option<BufferUsage>,
    texture_target: u32,
    is_software: bool,
}

impl ExportedSharedImage {
    /// The constructor of the C++ class. The C++ version has `ClientSharedImage`
    /// and the mojo traits as friends. Here it is public, so that the code that
    /// deserializes an export can build one.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mailbox: Mailbox,
        metadata: SharedImageMetadata,
        creation_sync_token: SyncToken,
        write_sync_token: SyncToken,
        read_sync_tokens: Vec<SyncToken>,
        debug_label: String,
        buffer_handle: Option<GpuMemoryBufferHandle>,
        buffer_usage: Option<BufferUsage>,
        texture_target: u32,
        is_software: bool,
    ) -> Self {
        Self {
            mailbox,
            metadata,
            creation_sync_token,
            write_sync_token,
            read_sync_tokens,
            debug_label,
            buffer_handle,
            buffer_usage,
            texture_target,
            is_software,
        }
    }

    /// `ExportedSharedImage::Clone`: the buffer handle is duplicated.
    pub fn clone_export(&self) -> Self {
        Self {
            mailbox: self.mailbox,
            metadata: self.metadata.clone(),
            creation_sync_token: self.creation_sync_token,
            write_sync_token: self.write_sync_token,
            read_sync_tokens: self.read_sync_tokens.clone(),
            debug_label: self.debug_label.clone(),
            buffer_handle: self
                .buffer_handle
                .as_ref()
                .map(|handle| handle.clone_handle()),
            buffer_usage: self.buffer_usage,
            texture_target: self.texture_target,
            is_software: self.is_software,
        }
    }

    /// The mailbox of the exported SharedImage.
    pub fn mailbox(&self) -> &Mailbox {
        &self.mailbox
    }

    /// The metadata of the exported SharedImage.
    pub fn metadata(&self) -> &SharedImageMetadata {
        &self.metadata
    }

    /// The texture target that the exporter used.
    pub fn texture_target(&self) -> u32 {
        self.texture_target
    }

    /// The write SyncToken of the export.
    pub fn write_sync_token(&self) -> &SyncToken {
        &self.write_sync_token
    }

    /// The read SyncTokens of the export.
    pub fn read_sync_tokens(&self) -> &[SyncToken] {
        &self.read_sync_tokens
    }
}

/// `ClientSharedImage::ScopedMapping`: CPU access to the mapped memory of a
/// SharedImage. The mapping is undone when this is dropped.
pub struct ScopedMapping {
    metadata: SharedImageMetadata,
    buffer: Option<SharedMappableBuffer>,
}

/// The pixel memory of one plane, with the info that `ScopedMapping` gives for
/// it. `pixmap()` borrows the memory.
pub struct PlanePixmap<'a> {
    info: SkImageInfo,
    row_bytes: usize,
    pixels: RefMut<'a, [u8]>,
}

impl PlanePixmap<'_> {
    /// The `SkPixmap` of the plane.
    pub fn pixmap(&self) -> SkPixmap<'_> {
        SkPixmap::new(self.info, self.row_bytes, &self.pixels)
    }
}

impl ScopedMapping {
    /// `ScopedMapping(metadata)`, before `Init`: nothing is mapped yet.
    fn new_uninitialized(metadata: SharedImageMetadata) -> Self {
        Self {
            metadata,
            buffer: None,
        }
    }

    /// `ScopedMapping::Create`: returns `None` when the buffer is missing or
    /// cannot be mapped.
    fn create(
        metadata: SharedImageMetadata,
        mappable_buffer: Option<SharedMappableBuffer>,
        is_already_mapped: bool,
    ) -> Option<ScopedMapping> {
        let mut scoped_mapping = Self::new_uninitialized(metadata);
        if scoped_mapping.init(mappable_buffer, is_already_mapped) {
            Some(scoped_mapping)
        } else {
            None
        }
    }

    /// `ScopedMapping::Init`. Returns false when there is no buffer, or when
    /// the buffer cannot be mapped. A buffer that is already mapped is not
    /// mapped again.
    fn init(
        &mut self,
        mappable_buffer: Option<SharedMappableBuffer>,
        is_already_mapped: bool,
    ) -> bool {
        let Some(mappable_buffer) = mappable_buffer else {
            return false;
        };
        if !is_already_mapped {
            let mapped = match mappable_buffer.try_borrow_mut() {
                Ok(mut buffer) => buffer.map(),
                // The memory of another mapping is in use, so the buffer is
                // not mapped here.
                Err(_) => false,
            };
            if !mapped {
                return false;
            }
        }
        self.buffer = Some(mappable_buffer);
        true
    }

    /// `ScopedMapping::StartCreateAsync`: maps the buffer, and calls
    /// `result_cb` with the mapping when it is done.
    ///
    /// The buffer is borrowed only while `map_async` is called. A callback
    /// that runs during that call only records its result, and the mapping is
    /// made after the borrow is released. Otherwise the callback would drop
    /// the mapping, which unmaps the buffer, while the borrow is still held.
    fn start_create_async(
        metadata: SharedImageMetadata,
        mappable_buffer: SharedMappableBuffer,
        result_cb: MapCallback,
    ) {
        let state: Rc<RefCell<MapAsyncState>> = Rc::new(RefCell::new(MapAsyncState::default()));
        let state_in_callback = Rc::clone(&state);
        mappable_buffer
            .borrow_mut()
            .map_async(Box::new(move |success| {
                let pending = {
                    let mut state = state_in_callback.borrow_mut();
                    match state.pending.take() {
                        Some(pending) => Some(pending),
                        None => {
                            // The callback ran before `map_async` returned.
                            state.result = Some(success);
                            None
                        }
                    }
                };
                if let Some(pending) = pending {
                    Self::finish_create_async(
                        pending.metadata,
                        pending.buffer,
                        pending.result_cb,
                        success,
                    );
                }
            }));
        let result = state.borrow_mut().result.take();
        match result {
            Some(success) => {
                Self::finish_create_async(metadata, mappable_buffer, result_cb, success)
            }
            None => {
                state.borrow_mut().pending = Some(PendingMap {
                    metadata,
                    buffer: mappable_buffer,
                    result_cb,
                });
            }
        }
    }

    /// `ScopedMapping::FinishCreateAsync`.
    fn finish_create_async(
        metadata: SharedImageMetadata,
        mappable_buffer: SharedMappableBuffer,
        result_cb: MapCallback,
        success: bool,
    ) {
        let mapping = if success {
            Self::create(metadata, Some(mappable_buffer), true)
        } else {
            None
        };
        result_cb(mapping);
    }

    /// `ScopedMapping::GetMemoryForPlane`: the writable memory of a plane.
    /// The whole memory of the plane is returned, as the C++ does on Ozone. On
    /// other systems the C++ cuts it after the last row.
    ///
    /// # Panics
    ///
    /// Panics if the mapping has no buffer, if the plane has no height or
    /// row, or if the memory of another mapping of the same buffer is in use.
    pub fn get_memory_for_plane(&self, plane_index: u32) -> RefMut<'_, [u8]> {
        let buffer = self
            .buffer
            .as_ref()
            .expect("ScopedMapping has no MappableBuffer");
        let size = self.size();
        let height_in_pixels = self
            .metadata
            .format
            .get_plane_size(plane_index as i32, size)
            .height();
        let row_size_in_bytes = shared_memory_row_size_for_shared_image_format(
            self.metadata.format,
            plane_index as i32,
            size.width(),
        )
        .expect("the row size of a plane is known");
        assert!(height_in_pixels > 0, "the plane has no height");
        assert!(row_size_in_bytes > 0, "the plane has no row");
        let plane = plane_index as usize;
        RefMut::map(buffer.borrow_mut(), |mapped| mapped.memory(plane))
    }

    /// `ScopedMapping::GetSkPixmapForPlane`. The info is the one of the image
    /// unless `sk_image_info_override` is given. The color type is the closest
    /// one that `ui_gfx_codec` has; a format with another color type gets
    /// `Unknown`. The color space is not set, because the Skia color space is
    /// not ported.
    ///
    /// # Panics
    ///
    /// Panics as `get_memory_for_plane` and `stride` do.
    pub fn get_sk_pixmap_for_plane(
        &self,
        plane_index: u32,
        sk_image_info_override: Option<SkImageInfo>,
    ) -> PlanePixmap<'_> {
        let info = sk_image_info_override.unwrap_or_else(|| {
            SkImageInfo::make(
                self.metadata.size.width(),
                self.metadata.size.height(),
                to_codec_color_type(to_closest_sk_color_type(self.metadata.format)),
                to_codec_alpha_type(self.metadata.alpha_type),
            )
        });
        let row_bytes = self.stride(plane_index);
        PlanePixmap {
            info,
            row_bytes,
            pixels: self.get_memory_for_plane(plane_index),
        }
    }

    /// `ScopedMapping::Stride`: the stride in bytes of a plane.
    ///
    /// # Panics
    ///
    /// Panics if the mapping has no buffer.
    pub fn stride(&self, plane_index: u32) -> usize {
        let buffer = self
            .buffer
            .as_ref()
            .expect("ScopedMapping has no MappableBuffer");
        let stride = buffer.borrow().stride(plane_index as usize);
        usize::try_from(stride).unwrap_or(0)
    }

    /// `ScopedMapping::Size`: the size of the image.
    pub fn size(&self) -> Size {
        self.metadata.size
    }

    /// `ScopedMapping::IsSharedMemory`: whether the buffer is shared memory.
    ///
    /// # Panics
    ///
    /// Panics if the mapping has no buffer.
    pub fn is_shared_memory(&self) -> bool {
        let buffer = self
            .buffer
            .as_ref()
            .expect("ScopedMapping has no MappableBuffer");
        buffer.borrow().get_type() == BufferType::SharedMemoryBuffer
    }
}

impl Drop for ScopedMapping {
    /// `~ScopedMapping`: unmaps the buffer, if the mapping has one.
    ///
    /// # Panics
    ///
    /// Panics if the memory of another mapping of the same buffer is in use.
    fn drop(&mut self) {
        if let Some(buffer) = &self.buffer {
            buffer.borrow_mut().unmap();
        }
    }
}

/// A `MapAsync` that has not finished: what its callback needs.
struct PendingMap {
    metadata: SharedImageMetadata,
    buffer: SharedMappableBuffer,
    result_cb: MapCallback,
}

/// The state that a `MapAsync` callback shares with `start_create_async`.
#[derive(Default)]
struct MapAsyncState {
    /// The result, when the callback ran before `map_async` returned.
    result: Option<bool>,
    /// The mapping to finish, when the callback runs later.
    pending: Option<PendingMap>,
}

/// The SyncToken state of a `ClientSharedImage`. It is kept in a `RefCell`, and
/// is never borrowed while an interface is called.
#[derive(Default)]
struct SyncState {
    /// Every token here is non-empty, as `StoreSyncTokenLocked` enforces.
    read_sync_token_map: BTreeMap<SyncPointClientId, SyncToken>,
    write_sync_token: SyncToken,
    /// True if a write SyncToken has been stored on this image. The export of
    /// a read-only importer then returns an empty write token.
    was_write_sync_token_updated: bool,
    /// The number of active scoped read accesses.
    num_readers: u32,
    /// Whether there exists an active scoped write access.
    has_writer: bool,
}

/// `gpu::ClientSharedImage`: a wrapper around a Mailbox and the metadata of a
/// SharedImage, for sharing between clients.
pub struct ClientSharedImage {
    mailbox: Mailbox,
    metadata: SharedImageMetadata,
    debug_label: String,
    creation_sync_token: Cell<SyncToken>,
    destruction_sync_token: Cell<SyncToken>,
    state: RefCell<SyncState>,
    mappable_buffer: Option<SharedMappableBuffer>,
    buffer_usage: Option<BufferUsage>,
    sii_holder: Option<Rc<SharedImageInterfaceHolder>>,
    /// The strong reference to the interface. Only set when the
    /// `UseStrongRefToSharedImageInterface` feature is enabled.
    sii: Option<Rc<dyn SharedImageInterface>>,
    /// `CopyNativeGmbToSharedMemoryAsync` runs on this task runner, created the
    /// first time it is needed.
    copy_native_buffer_to_shmem_task_runner: RefCell<Option<Rc<dyn SingleThreadTaskRunner>>>,
    texture_target: u32,
    is_software: bool,
    async_map_invoked_callback_for_testing: Option<AsyncMapInvokedCallback>,
    premapped_for_testing: bool,
    features: FeatureList,
}

impl ClientSharedImage {
    /// A `ClientSharedImage` with no buffer and no texture target yet. The
    /// constructors fill in the rest before they return it.
    fn base(
        mailbox: Mailbox,
        info: &SharedImageInfo,
        creation_sync_token: SyncToken,
        sii_holder: Option<Rc<SharedImageInterfaceHolder>>,
        features: FeatureList,
    ) -> Self {
        let sii = if features.is_enabled(&features::USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE) {
            sii_holder.as_ref().and_then(|holder| holder.get())
        } else {
            None
        };
        Self {
            mailbox,
            metadata: SharedImageMetadata::clone(info),
            debug_label: info.debug_label.clone(),
            creation_sync_token: Cell::new(creation_sync_token),
            destruction_sync_token: Cell::new(SyncToken::default()),
            state: RefCell::new(SyncState::default()),
            mappable_buffer: None,
            buffer_usage: None,
            sii_holder,
            sii,
            copy_native_buffer_to_shmem_task_runner: RefCell::new(None),
            texture_target: 0,
            is_software: false,
            async_map_invoked_callback_for_testing: None,
            premapped_for_testing: false,
            features,
        }
    }

    /// `ClientSharedImage(mailbox, info, sync_token, sii_holder, gmb_type)`: an
    /// image backed by a GpuMemoryBuffer of `gmb_type`, which the client gave or
    /// not. `sii_holder` must not be null.
    ///
    /// # Panics
    ///
    /// Panics if `mailbox` is zero, if `sii_holder` is missing, or if the
    /// texture target cannot be computed.
    pub fn new(
        mailbox: Mailbox,
        info: &SharedImageInfo,
        sync_token: SyncToken,
        sii_holder: Rc<SharedImageInterfaceHolder>,
        gmb_type: GpuMemoryBufferType,
        features: FeatureList,
    ) -> Rc<Self> {
        assert!(!mailbox.is_zero());
        let mut image = Self::base(mailbox, info, sync_token, Some(sii_holder), features);
        image.texture_target = compute_texture_target_for_shared_image(&image.metadata, gmb_type);
        image.store_sync_token_internal(sync_token, false);
        Rc::new(image)
    }

    /// `ClientSharedImage(mailbox, info, sync_token, sii_holder, mapping)`: an
    /// image in software, whose memory is a shared memory mapping.
    ///
    /// # Panics
    ///
    /// Panics as `new` does.
    pub fn from_mapping(
        mailbox: Mailbox,
        info: &SharedImageInfo,
        sync_token: SyncToken,
        sii_holder: Rc<SharedImageInterfaceHolder>,
        mapping: WritableSharedMemoryMapping,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Rc<Self> {
        let mut image = Self::base(mailbox, info, sync_token, Some(sii_holder), features);
        assert!(!mailbox.is_zero());
        image.texture_target = compute_texture_target_for_shared_image(
            &image.metadata,
            BufferType::SharedMemoryBuffer,
        );
        image.store_sync_token_internal(sync_token, false);
        image.mappable_buffer = factory
            .shared_memory_from_mapping(mapping, image.metadata.size, image.metadata.format)
            .map(|buffer| Rc::new(RefCell::new(buffer)));
        image.is_software = true;
        Rc::new(image)
    }

    /// `ClientSharedImage(mailbox, info, sync_token, handle_info, sii_holder,
    /// pool)`: an image backed by a GpuMemoryBuffer handle. The pool is not
    /// used on Linux.
    ///
    /// # Panics
    ///
    /// Panics if the mailbox is zero, if the handle cannot be made into a
    /// mappable buffer, or if the texture target cannot be computed.
    pub fn from_handle_info(
        mailbox: Mailbox,
        info: &SharedImageInfo,
        sync_token: SyncToken,
        handle_info: GpuMemoryBufferHandleInfo,
        sii_holder: Rc<SharedImageInterfaceHolder>,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Rc<Self> {
        let mut image = Self::base(mailbox, info, sync_token, Some(sii_holder), features);
        assert!(!mailbox.is_zero());
        let mappable = create_mappable_buffer_from_handle(
            factory,
            handle_info.handle,
            image.metadata.size,
            image.metadata.format,
            handle_info.buffer_usage,
        );
        let mappable = mappable.expect("the MappableBuffer of the handle was created");
        let mappable_type = mappable.get_type();
        image.mappable_buffer = Some(Rc::new(RefCell::new(mappable)));
        image.buffer_usage = Some(handle_info.buffer_usage);
        image.texture_target =
            compute_texture_target_for_shared_image(&image.metadata, mappable_type);
        image.store_sync_token_internal(sync_token, false);
        Rc::new(image)
    }

    /// The private `ClientSharedImage(exported_si, sii_holder, pool)`: an
    /// imported image that is owned by a SharedImageInterface.
    ///
    /// # Panics
    ///
    /// Panics as `import_unowned` does, and if `sii_holder` is missing.
    pub fn from_exported(
        exported_si: ExportedSharedImage,
        sii_holder: Rc<SharedImageInterfaceHolder>,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Rc<Self> {
        let image = Self::import_state(exported_si, Some(sii_holder), factory, features);
        Rc::new(image)
    }

    /// `ClientSharedImage::ImportUnowned`: an image that is not associated with
    /// a SharedImageInterface.
    ///
    /// # Panics
    ///
    /// Panics if the mailbox is zero, or if the texture target is zero where
    /// a texture target is needed.
    pub fn import_unowned(
        exported_shared_image: ExportedSharedImage,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Rc<Self> {
        Rc::new(Self::import_state(
            exported_shared_image,
            None,
            factory,
            features,
        ))
    }

    /// The constructor that imports an export. `sii_holder` is `None` for an
    /// unowned image.
    fn import_state(
        exported_si: ExportedSharedImage,
        sii_holder: Option<Rc<SharedImageInterfaceHolder>>,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Self {
        let ExportedSharedImage {
            mailbox,
            metadata,
            creation_sync_token,
            write_sync_token,
            read_sync_tokens,
            debug_label,
            buffer_handle,
            buffer_usage,
            texture_target,
            is_software,
        } = exported_si;
        assert!(!mailbox.is_zero());
        let mut image = Self {
            mailbox,
            metadata,
            debug_label,
            creation_sync_token: Cell::new(creation_sync_token),
            destruction_sync_token: Cell::new(SyncToken::default()),
            state: RefCell::new(SyncState::default()),
            mappable_buffer: None,
            buffer_usage,
            sii_holder: sii_holder.clone(),
            sii: None,
            copy_native_buffer_to_shmem_task_runner: RefCell::new(None),
            texture_target,
            is_software,
            async_map_invoked_callback_for_testing: None,
            premapped_for_testing: false,
            features,
        };
        if let Some(sii_holder) = &sii_holder {
            image.sii = if image
                .features
                .is_enabled(&features::USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE)
            {
                sii_holder.get()
            } else {
                None
            };
        }
        if let Some(handle) = buffer_handle {
            let usage = buffer_usage.expect("an export with a buffer has a buffer usage");
            image.mappable_buffer = create_mappable_buffer_from_handle(
                factory,
                handle,
                image.metadata.size,
                image.metadata.format,
                usage,
            )
            .map(|buffer| Rc::new(RefCell::new(buffer)));
        }
        assert!(
            cfg!(target_os = "fuchsia") || texture_target != 0,
            "the texture target of an import is not zero"
        );
        if image
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            // Set `write_sync_token` directly, so that
            // `was_write_sync_token_updated` stays false until this imported
            // instance writes.
            let mut state = image.state.borrow_mut();
            state.write_sync_token = write_sync_token;
            for sync_token in read_sync_tokens {
                store_sync_token_locked(&mut state, sync_token, true);
            }
        }
        image
    }

    /// `ClientSharedImage(mailbox, info)`: an unowned image, with the default
    /// texture target. Only used where the image comes from a copy output.
    ///
    /// # Panics
    ///
    /// Panics if the mailbox is zero.
    pub fn new_unowned(
        mailbox: Mailbox,
        info: &SharedImageInfo,
        features: FeatureList,
    ) -> Rc<Self> {
        assert!(!mailbox.is_zero());
        let mut image = Self::base(mailbox, info, SyncToken::default(), None, features);
        image.texture_target = GL_TEXTURE_2D;
        Rc::new(image)
    }

    /// The mailbox of the image.
    pub fn mailbox(&self) -> &Mailbox {
        &self.mailbox
    }

    /// The format of the image.
    pub fn format(&self) -> SharedImageFormat {
        self.metadata.format
    }

    /// `EstimatedSizeInBytes`: the estimated size of all layers, in bytes.
    pub fn estimated_size_in_bytes(&self) -> usize {
        self.format().estimated_size_in_bytes(self.size()) * self.metadata.array_layers as usize
    }

    /// The size of the image.
    pub fn size(&self) -> Size {
        self.metadata.size
    }

    /// The number of array layers.
    pub fn array_layers(&self) -> u32 {
        self.metadata.array_layers
    }

    /// The color space of the image.
    pub fn color_space(&self) -> &ColorSpace {
        &self.metadata.color_space
    }

    /// The surface origin of the image.
    pub fn surface_origin(&self) -> SurfaceOrigin {
        self.metadata.surface_origin
    }

    /// The alpha type of the image.
    pub fn alpha_type(&self) -> AlphaType {
        self.metadata.alpha_type
    }

    /// The usage of the image.
    pub fn usage(&self) -> SharedImageUsageSet {
        self.metadata.usage
    }

    /// The buffer usage the image was created with, if it has a buffer.
    pub fn buffer_usage(&self) -> Option<BufferUsage> {
        self.buffer_usage
    }

    /// The debug label of the image.
    pub fn debug_label(&self) -> &str {
        &self.debug_label
    }

    /// Whether the image is used in software.
    pub fn is_software(&self) -> bool {
        self.is_software
    }

    /// `HasHolder`: whether the image has a SharedImageInterface holder.
    pub fn has_holder(&self) -> bool {
        self.sii_holder.is_some()
    }

    /// `GetGpuMemoryBufferType`: the type of the buffer behind the image, or
    /// `EmptyBuffer`.
    pub fn get_gpu_memory_buffer_type(&self) -> GpuMemoryBufferType {
        match &self.mappable_buffer {
            Some(buffer) => buffer.borrow().get_type(),
            None => BufferType::EmptyBuffer,
        }
    }

    /// `CloneGpuMemoryBufferHandle`: a copy of the handle of the buffer.
    ///
    /// # Panics
    ///
    /// Panics unless the image has a buffer and is not in software.
    pub fn clone_gpu_memory_buffer_handle(&self) -> GpuMemoryBufferHandle {
        assert!(self.mappable_buffer.is_some() && !self.is_software);
        let buffer = self.mappable_buffer.as_ref().expect("buffer checked above");
        let handle = buffer.borrow().clone_handle();
        handle
    }

    /// `GetTextureTarget`: the GL texture target of the image.
    ///
    /// # Panics
    ///
    /// Panics if the texture target is zero, except on Fuchsia.
    pub fn get_texture_target(&self) -> u32 {
        assert!(
            cfg!(target_os = "fuchsia") || self.texture_target != 0,
            "the texture target is set"
        );
        self.texture_target
    }

    /// `GetGUIDForTracing`.
    pub fn get_guid_for_tracing(&self) -> MemoryAllocatorDumpGuid {
        get_shared_image_guid_for_tracing(&self.mailbox)
    }

    /// `Map`: maps the image into CPU memory. The image must have been created
    /// with CPU usage. Returns `None` if the buffer cannot be mapped.
    pub fn map(&self) -> Option<ScopedMapping> {
        ScopedMapping::create(self.metadata.clone(), self.mappable_buffer.clone(), false)
    }

    /// `MapAsync`. The result is given to `result_cb`, which may run now or
    /// later. In the testing mode, `async_map_invoked_callback_for_testing`
    /// decides when it runs.
    ///
    /// # Panics
    ///
    /// Panics if the image has no buffer and no testing callback.
    pub fn map_async(self: &Rc<Self>, result_cb: MapCallback) {
        if let Some(testing_callback) = &self.async_map_invoked_callback_for_testing {
            if self.premapped_for_testing {
                self.finish_map_async_for_tests(result_cb, true);
            } else {
                let image = Rc::clone(self);
                testing_callback(Box::new(move |success| {
                    image.finish_map_async_for_tests(result_cb, success);
                }));
            }
            return;
        }
        let buffer = self
            .mappable_buffer
            .clone()
            .expect("MapAsync needs a MappableBuffer");
        ScopedMapping::start_create_async(self.metadata.clone(), buffer, result_cb);
    }

    /// `FinishMapAsyncForTests`.
    fn finish_map_async_for_tests(&self, result_cb: MapCallback, success: bool) {
        let mapping = if success { self.map() } else { None };
        result_cb(mapping);
    }

    /// `MakeUnowned`: an unowned image with the same contents, made by an
    /// export and an import.
    pub fn make_unowned(
        self: &Rc<Self>,
        factory: &dyn MappableBufferFactory,
    ) -> Rc<ClientSharedImage> {
        Self::import_unowned(self.export(false), factory, self.features.clone())
    }

    /// `Export`: the image as an `ExportedSharedImage`. With `with_buffer_handle`,
    /// the export also has a copy of the buffer handle.
    ///
    /// # Panics
    ///
    /// Panics if a buffer is exported and the image has no buffer usage.
    pub fn export(&self, with_buffer_handle: bool) -> ExportedSharedImage {
        let creation = self.creation_sync_token.get();
        if creation.has_data() && !creation.verified_flush() {
            if let Some(sii) = self.get_shared_image_interface() {
                let mut verified = creation;
                sii.verify_sync_token(&mut verified);
                self.creation_sync_token.set(verified);
            } else {
                self.creation_sync_token.set(SyncToken::default());
            }
        }
        let mut write_sync_token = SyncToken::default();
        let mut read_sync_tokens = Vec::new();
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.verify_sync_tokens_locked();
            let state = self.state.borrow();
            write_sync_token = state.write_sync_token;
            read_sync_tokens = state.read_sync_token_map.values().copied().collect();
        }
        let mut buffer_handle = None;
        let mut buffer_usage = None;
        if with_buffer_handle {
            if let Some(buffer) = &self.mappable_buffer {
                let handle = buffer.borrow().clone_handle();
                buffer_handle = Some(handle);
                buffer_usage = Some(
                    self.buffer_usage
                        .expect("an image with a buffer has a usage"),
                );
            }
        }
        ExportedSharedImage::new(
            self.mailbox,
            self.metadata.clone(),
            // The token as it is now: verified above, or empty when the
            // interface is gone.
            self.creation_sync_token.get(),
            write_sync_token,
            read_sync_tokens,
            self.debug_label.clone(),
            buffer_handle,
            buffer_usage,
            self.texture_target,
            self.is_software,
        )
    }

    /// `CreateGpuFenceForSyncTokens`: waits on `sync_tokens` (or the tracked
    /// tokens of `shared_images` in automatic mode) on the GL context of
    /// `fence_helper`. Then `callback` gets a fence that signals when the GPU
    /// has finished the writes to `shared_images`, from any API.
    ///
    /// # Panics
    ///
    /// Panics if an image has no GL usage.
    pub fn create_gpu_fence_for_sync_tokens(
        features: &FeatureList,
        shared_images: Vec<Rc<ClientSharedImage>>,
        sync_tokens: Vec<SyncToken>,
        fence_helper: &SharedImageFenceHelper,
        context_support: &dyn ContextSupport,
        callback: GpuFenceCallback,
    ) {
        let gl = fence_helper.gl();
        Self::wait_sync_tokens_internal(features, &shared_images, &sync_tokens, gl);

        // A writer outside this GPU context leaves a fence on the shared image
        // when its access ends. Beginning a read access makes this context wait
        // on that fence, so the fence below also covers that writer's work.
        for shared_image in &shared_images {
            fence_helper
                .get_texture(shared_image)
                .begin_access(&SyncToken::default(), true)
                .end_access();
        }
        fence_helper.delete_unused_textures();

        let id = gl.create_gpu_fence_chromium();
        context_support.get_gpu_fence(id, callback);
        gl.destroy_gpu_fence_chromium(id);
    }

    /// `SignalLatestSyncToken` with a callback id. Runs `callback` when the
    /// latest token is released, unless `pending_callback_id` is already waiting
    /// for it. Returns the id of the latest token's callback.
    ///
    /// # Panics
    ///
    /// Panics if `context_support` is missing in automatic mode.
    pub fn signal_latest_sync_token_with_callback_id(
        features: &FeatureList,
        shared_images: &[Rc<ClientSharedImage>],
        sync_tokens: &[SyncToken],
        callback: OnceClosure,
        sii: &dyn SharedImageInterface,
        context_support: Option<&dyn ContextSupport>,
        pending_callback_id: u64,
    ) -> u64 {
        let mut latest_sync_token = SyncToken::default();
        if features.is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT) {
            let context_support =
                context_support.expect("automatic SyncToken management needs a ContextSupport");
            let client_id = context_support.get_sync_point_client_id();
            for shared_image in shared_images {
                let state = shared_image.state.borrow();
                if state.write_sync_token.get_client_id() == client_id
                    && state.write_sync_token.release_count() > latest_sync_token.release_count()
                {
                    latest_sync_token = state.write_sync_token;
                }
                if let Some(token) = state.read_sync_token_map.get(&client_id) {
                    if token.release_count() > latest_sync_token.release_count() {
                        latest_sync_token = *token;
                    }
                }
            }
        } else {
            for sync_token in sync_tokens {
                if sync_token.release_count() > latest_sync_token.release_count() {
                    latest_sync_token = *sync_token;
                }
            }
        }
        let callback_id = latest_sync_token.release_count();
        if callback_id == 0 {
            // All sync tokens are invalid, so run the callback now.
            callback();
        } else if callback_id != pending_callback_id {
            // The caller is not already waiting on this callback.
            sii.signal_sync_token(vec![latest_sync_token], callback);
        }
        callback_id
    }

    /// `SignalLatestSyncToken`: runs `callback` when all the tokens of
    /// `shared_images` (or `sync_tokens`) are released.
    pub fn signal_latest_sync_token(
        features: &FeatureList,
        shared_images: &[Rc<ClientSharedImage>],
        sync_tokens: Vec<SyncToken>,
        callback: OnceClosure,
        sii: &dyn SharedImageInterface,
    ) {
        let mut sync_tokens = sync_tokens;
        let has_valid_token = if features.is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            sync_tokens.clear();
            for shared_image in shared_images {
                sync_tokens.extend(shared_image.collect_sync_tokens(false));
            }
            !sync_tokens.is_empty()
        } else {
            sync_tokens.iter().any(|token| token.has_data())
        };
        if has_valid_token {
            sii.signal_sync_token(sync_tokens, callback);
        } else {
            callback();
        }
    }

    /// `IsSyncTokenSignaled`. In automatic mode, checks the tracked tokens that
    /// are on this context's sequence. Otherwise it checks `resource_sync_token`.
    ///
    /// # Panics
    ///
    /// Panics if `resource_sync_token` is empty in manual mode (a DCHECK in C++).
    pub fn is_sync_token_signaled(
        &self,
        context_support: &dyn ContextSupport,
        resource_sync_token: &SyncToken,
    ) -> bool {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            let client_id = context_support.get_sync_point_client_id();
            let (write, read) = {
                let state = self.state.borrow();
                (
                    state.write_sync_token,
                    state.read_sync_token_map.get(&client_id).copied(),
                )
            };
            if write.get_client_id() == client_id && !context_support.is_sync_token_signaled(&write)
            {
                return false;
            }
            if let Some(read) = read {
                if !context_support.is_sync_token_signaled(&read) {
                    return false;
                }
            }
            return true;
        }
        debug_assert!(
            resource_sync_token.has_data(),
            "the SyncToken was set by OrderingBarrier"
        );
        context_support.is_sync_token_signaled(resource_sync_token)
    }

    /// `WaitSyncTokenAndFinish(gl, sync_token)`: waits on the tokens of this
    /// image, then calls `Finish`.
    ///
    /// # Panics
    ///
    /// Panics if `gl` is missing, which the C++ `CHECK` also does.
    pub fn wait_sync_token_and_finish(&self, gl: &dyn GLES2Interface, sync_token: &SyncToken) {
        if !self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
            && !sync_token.has_data()
        {
            return;
        }
        self.wait_sync_token_internal(gl, sync_token, false);
        gl.finish();
    }

    /// `WaitSyncTokenAndFinish(images, sync_tokens, gl)`: waits on all the
    /// tokens, then calls `Finish`.
    pub fn wait_sync_token_and_finish_all(
        features: &FeatureList,
        shared_images: &[Rc<ClientSharedImage>],
        sync_tokens: &[SyncToken],
        gl: &dyn GLES2Interface,
    ) {
        Self::wait_sync_tokens_internal(features, shared_images, sync_tokens, gl);
        gl.finish();
    }

    /// `WaitSyncTokenAndSignal`: waits on all the tokens, flushes, and runs
    /// `callback` when the flushed token is released.
    pub fn wait_sync_token_and_signal(
        features: &FeatureList,
        shared_images: &[Rc<ClientSharedImage>],
        sync_tokens: &[SyncToken],
        gl: &dyn GLES2Interface,
        context_support: &dyn ContextSupport,
        callback: OnceClosure,
    ) {
        Self::wait_sync_tokens_internal(features, shared_images, sync_tokens, gl);
        gl.flush();
        let flushed = gl.gen_sync_token_chromium();
        context_support.signal_sync_token(&flushed, callback);
    }

    /// `WaitSyncTokenInternal`: in automatic mode, waits on the tracked tokens
    /// (ignoring `sync_token`). Otherwise waits on `sync_token`.
    fn wait_sync_token_internal(
        &self,
        ib: &dyn InterfaceBase,
        sync_token: &SyncToken,
        readonly: bool,
    ) {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            // The input `sync_token` is ignored: the tokens to wait on are
            // inside this image.
            let tokens = self.collect_sync_tokens(readonly);
            for token in tokens {
                ib.wait_sync_token_chromium(&token);
            }
        } else {
            ib.wait_sync_token_chromium(sync_token);
        }
    }

    /// `WaitSyncTokensInternal`: in automatic mode, each image waits on its own
    /// tracked tokens. Otherwise each token in `sync_tokens` is waited on.
    fn wait_sync_tokens_internal(
        features: &FeatureList,
        shared_images: &[Rc<ClientSharedImage>],
        sync_tokens: &[SyncToken],
        ib: &dyn InterfaceBase,
    ) {
        if features.is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT) {
            let dummy_sync_token = SyncToken::default();
            for shared_image in shared_images {
                shared_image.wait_sync_token_internal(ib, &dummy_sync_token, false);
            }
        } else {
            for sync_token in sync_tokens {
                ib.wait_sync_token_chromium(sync_token);
            }
        }
    }

    /// `GetSyncTokensForDisplayCompositor`: the tokens that the display
    /// compositor waits on before it reads or writes the image.
    pub fn get_sync_tokens_for_display_compositor(
        &self,
        sync_token: &SyncToken,
        readonly: bool,
    ) -> Vec<SyncToken> {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.collect_sync_tokens(readonly)
        } else if sync_token.has_data() {
            vec![*sync_token]
        } else {
            Vec::new()
        }
    }

    /// `GetSyncTokensForVideoFrame`: the same as
    /// `get_sync_tokens_for_display_compositor` with `readonly = false`.
    pub fn get_sync_tokens_for_video_frame(&self, sync_token: &SyncToken) -> Vec<SyncToken> {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.collect_sync_tokens(false)
        } else if sync_token.has_data() {
            vec![*sync_token]
        } else {
            Vec::new()
        }
    }

    /// `EndDisplayCompositorAccess`: in automatic mode, stores the token that
    /// the display compositor generated.
    pub fn end_display_compositor_access(&self, sync_token: &SyncToken) {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.store_sync_token_internal(*sync_token, true);
        }
    }

    /// `UpdateDestructionSyncToken`: the token that the destruction waits on.
    pub fn update_destruction_sync_token(&self, sync_token: &SyncToken) {
        self.destruction_sync_token.set(*sync_token);
    }

    /// `BackingWasExternallyUpdated(sync_token)`: tells the service that the
    /// backing was changed outside it. Returns a token that orders later
    /// service-side accesses after this call. In automatic mode the input token
    /// is ignored, and the returned token is empty.
    pub fn backing_was_externally_updated(&self, sync_token: &SyncToken) -> SyncToken {
        assert!(self.sii_holder.is_some());
        let Some(sii) = self.get_shared_image_interface() else {
            return SyncToken::default();
        };
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            // The caller has already ensured that the prior accesses completed.
            sii.update_shared_image(&SyncToken::default(), &self.mailbox);
        } else {
            sii.update_shared_image(sync_token, &self.mailbox);
        }
        let generated = sii.gen_unverified_sync_token();
        self.store_sync_token_internal(generated, false)
    }

    /// `BackingWasExternallyUpdated(fence)`: the same, with an acquire fence.
    pub fn backing_was_externally_updated_with_fence(
        &self,
        acquire_fence: Option<Box<GpuFence>>,
    ) -> SyncToken {
        assert!(self.sii_holder.is_some());
        let Some(sii) = self.get_shared_image_interface() else {
            return SyncToken::default();
        };
        sii.update_shared_image_with_fence(&SyncToken::default(), acquire_fence, &self.mailbox);
        let generated = sii.gen_unverified_sync_token();
        self.store_sync_token_internal(generated, false)
    }

    /// `CopyToGpuMemoryBuffer`: copies the image to its GpuMemoryBuffer, after
    /// the right tokens are waited on.
    pub fn copy_to_gpu_memory_buffer(&self, sync_token: &SyncToken) {
        assert!(self.sii_holder.is_some());
        let Some(sii) = self.get_shared_image_interface() else {
            return;
        };
        let sync_tokens = self.copy_sync_tokens(sync_token);
        sii.copy_to_gpu_memory_buffer(sync_tokens, &self.mailbox);
    }

    /// `CopyToGpuMemoryBufferAsync`: as above, and `callback` is run with
    /// whether the copy succeeded.
    pub fn copy_to_gpu_memory_buffer_async(
        &self,
        sync_token: &SyncToken,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        assert!(self.sii_holder.is_some());
        let Some(sii) = self.get_shared_image_interface() else {
            callback(false);
            return;
        };
        let sync_tokens = self.copy_sync_tokens(sync_token);
        sii.copy_to_gpu_memory_buffer_async(sync_tokens, &self.mailbox, callback);
    }

    /// The tokens that a copy to the GpuMemoryBuffer waits on.
    fn copy_sync_tokens(&self, sync_token: &SyncToken) -> Vec<SyncToken> {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.collect_sync_tokens(true)
        } else if sync_token.has_data() {
            vec![*sync_token]
        } else {
            Vec::new()
        }
    }

    /// `CreateForTesting()`: a RGBA 8888 image with the default texture target,
    /// and the default features.
    pub fn create_for_testing() -> Rc<Self> {
        Self::create_for_testing_format(
            components_viz_s1::shared_image_format::SinglePlaneFormat::RGBA_8888,
            GL_TEXTURE_2D,
        )
    }

    /// `CreateSoftwareForTesting()`: as `create_for_testing`, in software.
    pub fn create_software_for_testing() -> Rc<Self> {
        Self::create_for_testing_full(
            Mailbox::generate(&TESTING_RANDOM),
            &testing_metadata(
                components_viz_s1::shared_image_format::SinglePlaneFormat::RGBA_8888,
                ColorSpace::create_srgb(),
                SharedImageUsageSet::default(),
            ),
            SyncToken::default(),
            GL_TEXTURE_2D,
            true,
        )
    }

    /// `CreateForTesting(format, texture_target)`.
    pub fn create_for_testing_format(format: SharedImageFormat, texture_target: u32) -> Rc<Self> {
        let metadata = testing_metadata(
            format,
            ColorSpace::create_srgb(),
            SharedImageUsageSet::default(),
        );
        Self::create_for_testing_metadata_target(metadata, texture_target)
    }

    /// `CreateForTesting(color_space)`: an RGBA 8888 image in `color_space`.
    pub fn create_for_testing_color_space(color_space: ColorSpace) -> Rc<Self> {
        let metadata = testing_metadata(
            components_viz_s1::shared_image_format::SinglePlaneFormat::RGBA_8888,
            color_space,
            SharedImageUsageSet::default(),
        );
        Self::create_for_testing_metadata_target(metadata, GL_TEXTURE_2D)
    }

    /// `CreateForTesting(usage)`: an RGBA 8888 image with `usage`.
    pub fn create_for_testing_usage(usage: SharedImageUsageSet) -> Rc<Self> {
        let metadata = testing_metadata(
            components_viz_s1::shared_image_format::SinglePlaneFormat::RGBA_8888,
            ColorSpace::create_srgb(),
            usage,
        );
        Self::create_for_testing_metadata_target(metadata, GL_TEXTURE_2D)
    }

    /// `CreateForTesting(metadata)`.
    pub fn create_for_testing_metadata(metadata: &SharedImageMetadata) -> Rc<Self> {
        Self::create_for_testing_metadata_target(metadata.clone(), GL_TEXTURE_2D)
    }

    /// `CreateForTesting(metadata, texture_target)`: a random mailbox and an
    /// empty SyncToken.
    pub fn create_for_testing_metadata_target(
        metadata: SharedImageMetadata,
        texture_target: u32,
    ) -> Rc<Self> {
        Self::create_for_testing_full(
            Mailbox::generate(&TESTING_RANDOM),
            &metadata,
            SyncToken::default(),
            texture_target,
            false,
        )
    }

    /// `CreateForTesting(mailbox, metadata, sync_token, texture_target,
    /// is_software)`: an unowned image, with the given fields.
    pub fn create_for_testing_full(
        mailbox: Mailbox,
        metadata: &SharedImageMetadata,
        sync_token: SyncToken,
        texture_target: u32,
        is_software: bool,
    ) -> Rc<Self> {
        let exported = ExportedSharedImage::new(
            mailbox,
            metadata.clone(),
            sync_token,
            sync_token,
            Vec::new(),
            "CSICreateForTesting".to_string(),
            None,
            None,
            texture_target,
            is_software,
        );
        let factory = crate::test_support::TestMappableBufferFactory;
        let mut image = Self::import_state(exported, None, &factory, FeatureList::default());
        image.is_software = is_software;
        Rc::new(image)
    }

    /// `CreateForTesting(mailbox, metadata, sync_token, premapped, callback,
    /// buffer_usage, sii_holder)`: an image with a shared memory buffer that is
    /// mapped asynchronously through `callback`.
    ///
    /// # Panics
    ///
    /// Panics if the buffer cannot be created.
    #[allow(clippy::too_many_arguments)]
    pub fn create_for_testing_async_map(
        mailbox: Mailbox,
        metadata: &SharedImageMetadata,
        sync_token: SyncToken,
        premapped: bool,
        callback: AsyncMapInvokedCallback,
        buffer_usage: BufferUsage,
        sii_holder: Rc<SharedImageInterfaceHolder>,
        factory: &dyn MappableBufferFactory,
        features: FeatureList,
    ) -> Rc<Self> {
        let info = SharedImageInfo::from_metadata(metadata, "CSICreateForTesting")
            .expect("the metadata of a testing image is valid");
        let mut info = info;
        let handle = factory.allocate_for_testing(info.size, info.format, buffer_usage);
        let mappable = factory
            .shared_memory_from_handle(handle, info.size, info.format)
            .expect("the testing buffer is created");

        // The buffer is always shared memory here, so clear the external sampler
        // that the client may have set.
        if info.format.prefers_external_sampler() {
            info.format.clear_prefers_external_sampler();
            if info.alpha_type == AlphaType::Premul {
                info.alpha_type = AlphaType::Unpremul;
            }
        }
        let mut image = Self::base(mailbox, &info, sync_token, Some(sii_holder), features);
        image.texture_target = compute_texture_target_for_shared_image(
            &image.metadata,
            BufferType::SharedMemoryBuffer,
        );
        image.mappable_buffer = Some(Rc::new(RefCell::new(mappable)));
        image.async_map_invoked_callback_for_testing = Some(callback);
        image.premapped_for_testing = premapped;
        image.buffer_usage = Some(buffer_usage);
        image.store_sync_token_internal(sync_token, false);
        Rc::new(image)
    }

    /// `creation_sync_token()`.
    pub fn creation_sync_token(&self) -> SyncToken {
        self.creation_sync_token.get()
    }

    /// `OnMemoryDump`: links the buffer's dump to this image's dump.
    pub fn on_memory_dump(
        &self,
        pmd: &mut dyn ProcessMemoryDump,
        buffer_dump_guid: MemoryAllocatorDumpGuid,
        importance: i32,
    ) {
        let tracing_guid = self.get_guid_for_tracing();
        pmd.create_shared_global_allocator_dump(tracing_guid);
        pmd.add_ownership_edge(buffer_dump_guid, tracing_guid, importance);
    }

    /// `GetSharedImageInterface`: the interface, or `None` once it is gone.
    fn get_shared_image_interface(&self) -> Option<Rc<dyn SharedImageInterface>> {
        if self
            .features
            .is_enabled(&features::USE_STRONG_REF_TO_SHARED_IMAGE_INTERFACE)
        {
            self.sii.clone()
        } else {
            self.sii_holder.as_ref().and_then(|holder| holder.get())
        }
    }

    /// `BeginAccess`: checks the access and counts it.
    ///
    /// # Panics
    ///
    /// Panics if a read or a write access conflicts with an active one.
    fn begin_access(&self, readonly: bool) {
        let concurrent = self
            .metadata
            .usage
            .has(SHARED_IMAGE_USAGE_CONCURRENT_READ_WRITE);
        let mut state = self.state.borrow_mut();
        if readonly {
            assert!(!state.has_writer || concurrent);
            state.num_readers += 1;
        } else {
            assert!(!state.has_writer);
            assert!(state.num_readers == 0 || concurrent);
            state.has_writer = true;
        }
    }

    /// `EndAccess`: ends an access that `begin_access` counted.
    ///
    /// # Panics
    ///
    /// Panics if there is no matching access.
    fn end_access(&self, readonly: bool) {
        let mut state = self.state.borrow_mut();
        if readonly {
            assert!(state.num_readers > 0);
            state.num_readers -= 1;
        } else {
            assert!(state.has_writer);
            state.has_writer = false;
        }
    }

    /// `CreateGLTexture`: a texture of the image for `gl`.
    ///
    /// # Panics
    ///
    /// Panics unless the image has GLES2 read or write usage.
    pub fn create_gl_texture(
        self: &Rc<Self>,
        gl: Rc<dyn GLES2Interface>,
    ) -> Box<SharedImageTexture> {
        assert!(
            self.metadata.usage.has(SHARED_IMAGE_USAGE_GLES2_READ)
                || self.metadata.usage.has(SHARED_IMAGE_USAGE_GLES2_WRITE)
        );
        Box::new(SharedImageTexture::new(gl, Rc::clone(self)))
    }

    /// `BeginRasterAccess`: a raster access that waits on `sync_token`.
    ///
    /// # Panics
    ///
    /// Panics if the image has no raster usage.
    pub fn begin_raster_access(
        self: &Rc<Self>,
        raster_interface: Rc<dyn InterfaceBase>,
        sync_token: &SyncToken,
        readonly: bool,
    ) -> Box<RasterScopedAccess> {
        let has_raster_usage = self.metadata.usage.has(SHARED_IMAGE_USAGE_RASTER_READ)
            || self.metadata.usage.has(SHARED_IMAGE_USAGE_RASTER_WRITE)
            || self
                .metadata
                .usage
                .has(SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE);
        assert!(has_raster_usage);
        Box::new(RasterScopedAccess::new(
            raster_interface,
            Rc::clone(self),
            sync_token,
            readonly,
        ))
    }

    /// `BeginGLAccessForCopySharedImage`: a raster access, for the copy of a
    /// SharedImage with GL.
    pub fn begin_gl_access_for_copy_shared_image(
        self: &Rc<Self>,
        gl_interface: Rc<dyn InterfaceBase>,
        sync_token: &SyncToken,
        readonly: bool,
    ) -> Box<RasterScopedAccess> {
        self.begin_raster_access(gl_interface, sync_token, readonly)
    }

    /// `BeginWebGPUTextureAccess`.
    ///
    /// # Panics
    ///
    /// Panics unless the image has WebGPU read or write usage.
    pub fn begin_webgpu_texture_access(
        self: &Rc<Self>,
        webgpu: Rc<dyn WebGPUInterface>,
        sync_token: &SyncToken,
        device: WGPUDevice,
        desc: &TextureDescriptor,
        usage: u64,
        mailbox_flags: MailboxFlags,
    ) -> Box<WebGPUTextureScopedAccess> {
        assert!(
            self.metadata.usage.has(SHARED_IMAGE_USAGE_WEBGPU_READ)
                || self.metadata.usage.has(SHARED_IMAGE_USAGE_WEBGPU_WRITE)
        );
        Box::new(WebGPUTextureScopedAccess::new(
            webgpu,
            Rc::clone(self),
            sync_token,
            device,
            desc,
            usage,
            mailbox_flags,
        ))
    }

    /// `BeginWebGPUBufferAccess`.
    ///
    /// # Panics
    ///
    /// Panics unless the image has the WebGPU usages that the feature needs.
    pub fn begin_webgpu_buffer_access(
        self: &Rc<Self>,
        webgpu: Rc<dyn WebGPUInterface>,
        sync_token: &SyncToken,
        device: WGPUDevice,
        desc: &BufferDescriptor,
        usage: u64,
        mailbox_flags: MailboxFlags,
    ) -> Box<WebGPUBufferScopedAccess> {
        if self
            .features
            .is_enabled(&features::ENFORCE_PRODUCE_DAWN_BUFFER_USAGE)
        {
            assert!(self.metadata.usage.has_all(
                SHARED_IMAGE_USAGE_WEBGPU_READ
                    | SHARED_IMAGE_USAGE_WEBGPU_WRITE
                    | SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER
            ));
        } else {
            assert!(self
                .metadata
                .usage
                .has(SHARED_IMAGE_USAGE_WEBGPU_SHARED_BUFFER));
        }
        Box::new(WebGPUBufferScopedAccess::new(
            webgpu,
            Rc::clone(self),
            sync_token,
            device,
            desc,
            usage,
            mailbox_flags,
        ))
    }

    /// `BeginWebNNAccess`: calls `begin_access_fn` with the access and the
    /// tokens to wait on.
    ///
    /// # Panics
    ///
    /// Panics unless the image has WebNN shared tensor usage.
    pub fn begin_webnn_access(
        self: &Rc<Self>,
        begin_access_fn: &mut dyn FnMut(Box<WebNNScopedAccess>, &[SyncToken]),
        sync_token: &SyncToken,
    ) {
        assert!(self
            .metadata
            .usage
            .has(SHARED_IMAGE_USAGE_WEBNN_SHARED_TENSOR));
        let sync_tokens = if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            // The input `sync_token` is ignored: the tokens are inside the image.
            self.verify_and_collect_sync_tokens()
        } else {
            vec![*sync_token]
        };
        let scoped_access = Box::new(WebNNScopedAccess::new(Rc::clone(self)));
        begin_access_fn(scoped_access, &sync_tokens);
    }

    /// `EndImport(sync_token)`: the export result for an import that used
    /// `sync_token`.
    pub fn end_import(&self, sync_token: &SyncToken) -> SharedImageExportResult {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            // The input token was stored in this image already.
            self.pack_export_result_internal()
        } else {
            SharedImageExportResult::new(
                SyncToken::default(),
                if sync_token.has_data() {
                    vec![*sync_token]
                } else {
                    Vec::new()
                },
            )
        }
    }

    /// `EndImport(sync_tokens)`: the export result for an import that used
    /// `sync_tokens`.
    pub fn end_import_all(&self, sync_tokens: &[SyncToken]) -> SharedImageExportResult {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.pack_export_result_internal()
        } else {
            let read_sync_tokens: Vec<SyncToken> = sync_tokens
                .iter()
                .copied()
                .filter(|token| token.has_data())
                .collect();
            SharedImageExportResult::new(SyncToken::default(), read_sync_tokens)
        }
    }

    /// `EndExport`: unpacks an export. In manual mode the result has at most
    /// one read token, and nothing else.
    pub fn end_export(&self, result: SharedImageExportResult) -> SyncToken {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.end_export_internal(result);
            SyncToken::default()
        } else {
            if result.write_sync_token.has_data() || result.read_sync_tokens.len() > 1 {
                // An unexpected payload in manual mode, which the C++ logs.
                return SyncToken::default();
            }
            result.read_sync_tokens.first().copied().unwrap_or_default()
        }
    }

    /// `EndExportAsVector`: unpacks an export into a list of read tokens. In
    /// manual mode a write token is an error, which gives an empty list.
    pub fn end_export_as_vector(&self, result: SharedImageExportResult) -> Vec<SyncToken> {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.end_export_internal(result);
            Vec::new()
        } else if result.write_sync_token.has_data() {
            Vec::new()
        } else {
            result.read_sync_tokens
        }
    }

    /// `CollectSyncTokensLocked` with the state borrowed. With `readonly`, only
    /// the write token is collected. Otherwise the read tokens are collected
    /// too, and the write token only if its sequence has no read token.
    fn collect_sync_tokens_locked(state: &SyncState, readonly: bool) -> Vec<SyncToken> {
        let mut sync_tokens = Vec::new();
        if readonly {
            if state.write_sync_token.has_data() {
                sync_tokens.push(state.write_sync_token);
            }
            return sync_tokens;
        }
        if state.write_sync_token.has_data()
            && !state
                .read_sync_token_map
                .contains_key(&state.write_sync_token.get_client_id())
        {
            sync_tokens.push(state.write_sync_token);
        }
        sync_tokens.extend(state.read_sync_token_map.values().copied());
        sync_tokens
    }

    /// `CollectSyncTokens`.
    fn collect_sync_tokens(&self, readonly: bool) -> Vec<SyncToken> {
        let state = self.state.borrow();
        Self::collect_sync_tokens_locked(&state, readonly)
    }

    /// `VerifySyncTokensLocked`: marks the tokens that the interface can verify
    /// as verified, and flushes once if any were marked.
    fn verify_sync_tokens_locked(&self) {
        let Some(sii) = self.get_shared_image_interface() else {
            return;
        };
        // The interface is called without the state borrowed. Only this
        // function changes these tokens, so the copies stay current.
        let (mut write, reads) = {
            let state = self.state.borrow();
            let reads: Vec<(SyncPointClientId, SyncToken)> = state
                .read_sync_token_map
                .iter()
                .map(|(client, token)| (*client, *token))
                .collect();
            (state.write_sync_token, reads)
        };
        let mut flush_required = false;
        let write_changed =
            write.has_data() && !write.verified_flush() && sii.can_verify_sync_token(&write);
        if write_changed {
            flush_required = true;
            write.set_verify_flush();
        }
        let mut verified_reads = Vec::with_capacity(reads.len());
        for (client, mut token) in reads {
            if !token.verified_flush() && sii.can_verify_sync_token(&token) {
                flush_required = true;
                token.set_verify_flush();
            }
            verified_reads.push((client, token));
        }
        {
            let mut state = self.state.borrow_mut();
            if write_changed {
                state.write_sync_token = write;
            }
            for (client, token) in verified_reads {
                if let Some(entry) = state.read_sync_token_map.get_mut(&client) {
                    *entry = token;
                }
            }
        }
        if flush_required {
            sii.verify_flush();
        }
    }

    /// `VerifyAndCollectSyncTokens`: verifies the tracked tokens, then collects
    /// them as for a write.
    fn verify_and_collect_sync_tokens(&self) -> Vec<SyncToken> {
        self.verify_sync_tokens_locked();
        self.collect_sync_tokens(false)
    }

    /// `StoreSyncTokenInternal`: in automatic mode, stores the token and returns
    /// an empty token. In manual mode, returns the token for the caller.
    fn store_sync_token_internal(&self, sync_token: SyncToken, readonly: bool) -> SyncToken {
        if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            let mut state = self.state.borrow_mut();
            store_sync_token_locked(&mut state, sync_token, readonly);
            SyncToken::default()
        } else {
            sync_token
        }
    }

    /// `PackExportResultInternal`: the export of this image's tokens.
    fn pack_export_result_internal(&self) -> SharedImageExportResult {
        self.verify_sync_tokens_locked();
        let state = self.state.borrow();
        let write = if state.was_write_sync_token_updated {
            state.write_sync_token
        } else {
            SyncToken::default()
        };
        let reads: Vec<SyncToken> = state.read_sync_token_map.values().copied().collect();
        SharedImageExportResult::new(write, reads)
    }

    /// `EndExportInternal`: stores the tokens of an export. A write token goes
    /// first, so that it clears the old read tokens.
    fn end_export_internal(&self, result: SharedImageExportResult) {
        let mut state = self.state.borrow_mut();
        if result.write_sync_token.has_data() {
            store_sync_token_locked(&mut state, result.write_sync_token, false);
        }
        for sync_token in result.read_sync_tokens {
            store_sync_token_locked(&mut state, sync_token, true);
        }
    }

    /// `GenSyncTokenInternal`: generates a token on `ib` and stores it. Without
    /// an interface in automatic mode, the token is verified now.
    fn gen_sync_token_internal(&self, ib: &dyn InterfaceBase, readonly: bool) -> SyncToken {
        let sync_token = if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            if self.get_shared_image_interface().is_some() {
                ib.gen_unverified_sync_token_chromium()
            } else {
                ib.gen_sync_token_chromium()
            }
        } else {
            ib.gen_unverified_sync_token_chromium()
        };
        self.store_sync_token_internal(sync_token, readonly)
    }

    /// `CopyNativeGmbToSharedMemoryAsync`: copies a native buffer into shared
    /// memory through the interface. Without an interface, or if the interface
    /// drops the callback without an answer, `callback` gets false.
    pub fn copy_native_gmb_to_shared_memory_async(
        &self,
        buffer_handle: GpuMemoryBufferHandle,
        memory_region: UnsafeSharedMemoryRegion,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let Some(sii) = self.get_shared_image_interface() else {
            callback(false);
            return;
        };
        // As `mojo::WrapCallbackWithDefaultInvokeIfNotRun` does.
        let mut callback = FalseIfNotRun(Some(callback));
        sii.copy_native_gmb_to_shared_memory_async(
            buffer_handle,
            memory_region,
            Box::new(move |success| {
                if let Some(callback) = callback.0.take() {
                    callback(success);
                }
            }),
        );
    }

    /// `RunOnTaskRunner`: runs the copy callback on a task runner, so that a
    /// callback that waits for the copy does not block its own thread. The
    /// runner is made by `create_task_runner` the first time. In the C++ only the
    /// DXGI and AHB buffers call this, which are Windows and Android code.
    ///
    /// # Panics
    ///
    /// Panics if `create_task_runner` gives no task runner.
    pub fn run_on_task_runner(
        &self,
        callback: CopyNativeBufferToShMemCallback,
        buffer_handle: GpuMemoryBufferHandle,
        memory_region: UnsafeSharedMemoryRegion,
        result_cb: Box<dyn FnOnce(bool)>,
        create_task_runner: &dyn Fn() -> Option<Rc<dyn SingleThreadTaskRunner>>,
    ) {
        if self
            .copy_native_buffer_to_shmem_task_runner
            .borrow()
            .is_none()
        {
            let runner = create_task_runner();
            assert!(runner.is_some(), "the task runner is created");
            *self.copy_native_buffer_to_shmem_task_runner.borrow_mut() = runner;
        }
        let runner = self
            .copy_native_buffer_to_shmem_task_runner
            .borrow()
            .clone();
        let Some(runner) = runner else {
            return;
        };
        if !runner.belongs_to_current_thread() {
            runner.post_task(Box::new(move || {
                callback(buffer_handle, memory_region, result_cb);
            }));
            return;
        }
        callback(buffer_handle, memory_region, result_cb);
    }

    /// `GetStrideForVideoFrame`: the stride of a plane, for VideoFrame.
    ///
    /// # Panics
    ///
    /// Panics if the image has no buffer and is not a testing image.
    pub fn get_stride_for_video_frame(&self, plane_index: u32) -> usize {
        if self.async_map_invoked_callback_for_testing.is_some() {
            return shared_memory_row_size_for_shared_image_format(
                self.format(),
                plane_index as i32,
                self.size().width(),
            )
            .expect("the row size of a plane is known");
        }
        let buffer = self
            .mappable_buffer
            .as_ref()
            .expect("the image has a MappableBuffer");
        let stride = buffer.borrow().stride(plane_index as usize);
        usize::try_from(stride).unwrap_or(0)
    }

    /// `IsSharedMemoryForVideoFrame`: whether the buffer is shared memory,
    /// without mapping it.
    ///
    /// # Panics
    ///
    /// Panics if the image has no buffer and is not a testing image.
    pub fn is_shared_memory_for_video_frame(&self) -> bool {
        if self.async_map_invoked_callback_for_testing.is_some() {
            return true;
        }
        let buffer = self
            .mappable_buffer
            .as_ref()
            .expect("the image has a MappableBuffer");
        buffer.borrow().get_type() == BufferType::SharedMemoryBuffer
    }

    /// `AsyncMappingIsNonBlocking`.
    ///
    /// # Panics
    ///
    /// Panics if the image has no buffer and is not a testing image.
    pub fn async_mapping_is_non_blocking(&self) -> bool {
        if self.async_map_invoked_callback_for_testing.is_some() {
            return true;
        }
        let buffer = self
            .mappable_buffer
            .as_ref()
            .expect("the image has a MappableBuffer");
        let non_blocking = buffer.borrow().async_mapping_is_non_blocking();
        non_blocking
    }

    /// `BeginAccess` for the scoped accesses of this image, as a pair with
    /// `end_access_for_scope`.
    pub(crate) fn begin_access_for_scope(&self, readonly: bool) {
        self.begin_access(readonly);
    }

    /// `EndAccess` for the scoped accesses of this image.
    pub(crate) fn end_access_for_scope(&self, readonly: bool) {
        self.end_access(readonly);
    }

    /// `WaitSyncTokenInternal` for the scoped accesses of this image.
    pub(crate) fn wait_for_scope(
        &self,
        ib: &dyn InterfaceBase,
        sync_token: &SyncToken,
        readonly: bool,
    ) {
        self.wait_sync_token_internal(ib, sync_token, readonly);
    }

    /// `GenSyncTokenInternal` for the scoped accesses of this image.
    pub(crate) fn gen_for_scope(&self, ib: &dyn InterfaceBase, readonly: bool) -> SyncToken {
        self.gen_sync_token_internal(ib, readonly)
    }

    /// `StoreSyncTokenInternal` for the scoped accesses of this image.
    pub(crate) fn store_for_scope(&self, sync_token: SyncToken, readonly: bool) -> SyncToken {
        self.store_sync_token_internal(sync_token, readonly)
    }
}

/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun(callback, false)`: runs the
/// callback with false when it is dropped before it was run.
struct FalseIfNotRun(Option<Box<dyn FnOnce(bool)>>);

impl Drop for FalseIfNotRun {
    fn drop(&mut self) {
        if let Some(callback) = self.0.take() {
            callback(false);
        }
    }
}

impl Drop for ClientSharedImage {
    /// `~ClientSharedImage`: destroys the image on its SharedImageInterface,
    /// with the tokens it needs. An image without a holder has nothing to do.
    fn drop(&mut self) {
        if self.sii_holder.is_none() {
            return;
        }
        let Some(sii) = self.get_shared_image_interface() else {
            return;
        };
        let sync_tokens = if self
            .features
            .is_enabled(&features::USE_AUTOMATIC_SYNC_TOKEN_MANAGEMENT)
        {
            self.collect_sync_tokens(false)
        } else {
            let destruction = self.destruction_sync_token.get();
            if destruction.has_data() {
                vec![destruction]
            } else {
                Vec::new()
            }
        };
        sii.destroy_shared_image(sync_tokens, &self.mailbox);
    }
}

/// `TestRandom`: the source of mailboxes for the testing images. The mailboxes
/// only need to be different, so a counter is enough.
static TESTING_RANDOM: TestingRandom = TestingRandom;

/// The random source of the testing images.
struct TestingRandom;

impl third_party_api::crypto::SecureRandom for TestingRandom {
    fn fill(&self, out: &mut [u8]) {
        thread_local! {
            static COUNTER: Cell<u64> = const { Cell::new(0x9e37_79b9_7f4a_7c15) };
        }
        COUNTER.with(|counter| {
            for byte in out.iter_mut() {
                // A xorshift step on the counter, then one byte of it.
                let mut value = counter.get();
                value ^= value << 13;
                value ^= value >> 7;
                value ^= value << 17;
                counter.set(value);
                *byte = value as u8;
            }
        });
    }
}

/// `StoreSyncTokenLocked`: stores `sync_token` as a read or a write token.
///
/// A write token replaces all the read tokens. A read token replaces the token
/// of its sequence only when it is newer, or when it is the same and verified.
fn store_sync_token_locked(state: &mut SyncState, sync_token: SyncToken, readonly: bool) {
    if !sync_token.has_data() {
        return;
    }
    if !readonly {
        state.read_sync_token_map.clear();
        state.write_sync_token = sync_token;
        state.was_write_sync_token_updated = true;
        return;
    }
    let client_id = sync_token.get_client_id();
    if state.write_sync_token.get_client_id() == client_id
        && sync_token.release_count() <= state.write_sync_token.release_count()
    {
        return;
    }
    match state.read_sync_token_map.get_mut(&client_id) {
        None => {
            state.read_sync_token_map.insert(client_id, sync_token);
        }
        Some(existing) => {
            // The same sequence has an entry. Replace it only with a newer
            // token, or with a verified token of the same count.
            if sync_token.release_count() > existing.release_count()
                || (sync_token.release_count() == existing.release_count()
                    && sync_token.verified_flush())
            {
                *existing = sync_token;
            }
        }
    }
}

/// `ComputeTextureTargetForSharedImage` on Ozone (and not Android or
/// Fuchsia): a format that prefers an external sampler needs a native buffer,
/// and gets the external texture target. Other formats use `GL_TEXTURE_2D`.
fn compute_texture_target_for_shared_image(
    metadata: &SharedImageMetadata,
    client_gmb_type: GpuMemoryBufferType,
) -> u32 {
    assert!(metadata.array_layers >= 1);
    assert_eq!(metadata.array_layers, 1);
    if !metadata.format.prefers_external_sampler() {
        return GL_TEXTURE_2D;
    }
    // The client should configure an image to use external sampling only if it
    // gave a native buffer to back the image.
    assert!(gmb_is_native(client_gmb_type));
    GL_TEXTURE_EXTERNAL_OES
}

/// `GMBIsNative`: the buffer is a native buffer, not shared memory or nothing.
fn gmb_is_native(gmb_type: GpuMemoryBufferType) -> bool {
    gmb_type != BufferType::EmptyBuffer && gmb_type != BufferType::SharedMemoryBuffer
}

/// `CreateMappableBufferFromHandle`: the mappable buffer of a handle, made by
/// `factory`. An empty handle is not allowed.
///
/// # Panics
///
/// Panics for an empty handle, which the C++ `NOTREACHED` also does.
fn create_mappable_buffer_from_handle(
    factory: &dyn MappableBufferFactory,
    handle: GpuMemoryBufferHandle,
    size: Size,
    format: SharedImageFormat,
    usage: BufferUsage,
) -> Option<Box<dyn MappableBuffer>> {
    match handle.r#type {
        BufferType::EmptyBuffer => panic!("NOTREACHED: an empty GpuMemoryBufferHandle"),
        BufferType::SharedMemoryBuffer => factory.shared_memory_from_handle(handle, size, format),
        BufferType::NativePixmap => factory.native_pixmap_from_handle(handle, size, format, usage),
    }
}

/// `SkColorType` of the `ui_gfx_codec` crate for the closest color type of a
/// format. The colour types that the codec does not have are `Unknown`.
fn to_codec_color_type(color_type: Option<VizSkColorType>) -> SkColorType {
    match color_type {
        Some(VizSkColorType::Color(ColorType::RGBA_8888)) => SkColorType::Rgba8888,
        Some(VizSkColorType::Color(ColorType::BGRA_8888)) => SkColorType::Bgra8888,
        _ => SkColorType::Unknown,
    }
}

/// The `ui_gfx_codec` alpha type of a Skia alpha type. The values are the same.
fn to_codec_alpha_type(alpha_type: AlphaType) -> SkAlphaType {
    match alpha_type {
        AlphaType::Unknown => SkAlphaType::Unknown,
        AlphaType::Opaque => SkAlphaType::Opaque,
        AlphaType::Premul => SkAlphaType::Premul,
        AlphaType::Unpremul => SkAlphaType::Unpremul,
    }
}

/// The metadata of a testing image: a 64 by 64 image in `color_space`, with
/// the top left origin and an opaque alpha type.
fn testing_metadata(
    format: SharedImageFormat,
    color_space: ColorSpace,
    usage: SharedImageUsageSet,
) -> SharedImageMetadata {
    SharedImageMetadata {
        format,
        size: Size::new(64, 64),
        color_space,
        surface_origin: SurfaceOrigin::TopLeft,
        alpha_type: AlphaType::Opaque,
        usage,
        array_layers: 1,
    }
}

/// `gpu::SharedImageTexture`: a GL texture of a SharedImage. Its
/// `begin_access` gives a scoped access for reads or writes.
pub struct SharedImageTexture {
    gl: Rc<dyn GLES2Interface>,
    shared_image: Rc<ClientSharedImage>,
    id: u32,
    has_active_access: Cell<bool>,
}

impl SharedImageTexture {
    /// `SharedImageTexture(gl, shared_image)`: waits on the creation token and
    /// creates the texture.
    ///
    /// # Panics
    ///
    /// Panics if `gl` or the image is missing (the C++ `CHECK`s).
    fn new(gl: Rc<dyn GLES2Interface>, shared_image: Rc<ClientSharedImage>) -> Self {
        gl.wait_sync_token_chromium(&shared_image.creation_sync_token());
        let id = gl.create_and_tex_storage_2d_shared_image_chromium(shared_image.mailbox());
        Self {
            gl,
            shared_image,
            id,
            has_active_access: Cell::new(false),
        }
    }

    /// `BeginAccess(sync_token, readonly)`: a scoped access to the texture.
    ///
    /// # Panics
    ///
    /// Panics if another access is active, or if the image lacks the GLES2
    /// usage of the access.
    pub fn begin_access(&self, sync_token: &SyncToken, readonly: bool) -> Box<ScopedAccess<'_>> {
        assert!(!self.has_active_access.get());
        if readonly {
            assert!(self.shared_image.usage().has(SHARED_IMAGE_USAGE_GLES2_READ));
        } else {
            assert!(self
                .shared_image
                .usage()
                .has(SHARED_IMAGE_USAGE_GLES2_WRITE));
        }
        self.has_active_access.set(true);
        self.shared_image.begin_access_for_scope(readonly);
        Box::new(ScopedAccess::new(self, sync_token, readonly))
    }

    /// `DidEndAccess(readonly)`: the end of an access on the texture.
    fn did_end_access(&self, readonly: bool) {
        self.has_active_access.set(false);
        self.shared_image.end_access_for_scope(readonly);
    }

    /// `id()`: the GL texture ID.
    pub fn id(&self) -> u32 {
        self.id
    }
}

impl Drop for SharedImageTexture {
    /// `~SharedImageTexture`: deletes the texture.
    ///
    /// # Panics
    ///
    /// Panics if an access is still active.
    fn drop(&mut self) {
        assert!(!self.has_active_access.get());
        self.gl.delete_textures(&[self.id]);
    }
}

/// `SharedImageTexture::ScopedAccess`: a read or write access to a texture.
/// It must be ended with `end_access`.
pub struct ScopedAccess<'a> {
    texture: &'a SharedImageTexture,
    readonly: bool,
    is_access_ended: bool,
}

impl<'a> ScopedAccess<'a> {
    /// `ScopedAccess(texture, sync_token, readonly)`: waits on the tokens and
    /// begins the GL access.
    fn new(texture: &'a SharedImageTexture, sync_token: &SyncToken, readonly: bool) -> Self {
        texture
            .shared_image
            .wait_for_scope(texture.gl.as_ref(), sync_token, readonly);
        let mode = if readonly {
            GL_SHARED_IMAGE_ACCESS_MODE_READ_CHROMIUM
        } else {
            GL_SHARED_IMAGE_ACCESS_MODE_READWRITE_CHROMIUM
        };
        texture
            .gl
            .begin_shared_image_access_direct_chromium(texture.id(), mode);
        Self {
            texture,
            readonly,
            is_access_ended: false,
        }
    }

    /// `texture_id()`.
    pub fn texture_id(&self) -> u32 {
        self.texture.id()
    }

    /// `ScopedAccess::EndAccess`: ends the GL access, and returns the token for
    /// it.
    pub fn end_access(mut self) -> SyncToken {
        let texture = self.texture;
        texture
            .gl
            .end_shared_image_access_direct_chromium(texture.id());
        self.is_access_ended = true;
        texture.did_end_access(self.readonly);
        texture
            .shared_image
            .gen_for_scope(texture.gl.as_ref(), self.readonly)
    }
}

impl Drop for ScopedAccess<'_> {
    /// `~ScopedAccess`: the access must have been ended.
    ///
    /// # Panics
    ///
    /// Panics if the access was not ended.
    fn drop(&mut self) {
        assert!(self.is_access_ended, "the scoped access was not ended");
    }
}

/// `gpu::SharedImageFenceHelper`: the textures that `create_gpu_fence_for_sync_tokens`
/// keeps across frames, one for each shared image. It holds each image until
/// nothing else refers to it.
pub struct SharedImageFenceHelper {
    gl: Rc<dyn GLES2Interface>,
    textures: RefCell<Vec<(Rc<ClientSharedImage>, Rc<SharedImageTexture>)>>,
}

impl SharedImageFenceHelper {
    /// `SharedImageFenceHelper(gl)`.
    ///
    /// # Panics
    ///
    /// Panics if `gl` is missing, which the C++ `CHECK` also does.
    pub fn new(gl: Rc<dyn GLES2Interface>) -> Self {
        Self {
            gl,
            textures: RefCell::new(Vec::new()),
        }
    }

    /// `gl()`.
    fn gl(&self) -> &dyn GLES2Interface {
        self.gl.as_ref()
    }

    /// `GetTexture(shared_image)`: the texture of `shared_image`, which is
    /// created on first use.
    fn get_texture(&self, shared_image: &Rc<ClientSharedImage>) -> Rc<SharedImageTexture> {
        let existing = self
            .textures
            .borrow()
            .iter()
            .find(|(image, _)| Rc::ptr_eq(image, shared_image))
            .map(|(_, texture)| Rc::clone(texture));
        if let Some(texture) = existing {
            return texture;
        }
        // The texture is created without the list borrowed, since that calls
        // the GL interface.
        let texture: Rc<SharedImageTexture> =
            Rc::from(shared_image.create_gl_texture(Rc::clone(&self.gl)));
        self.textures
            .borrow_mut()
            .push((Rc::clone(shared_image), Rc::clone(&texture)));
        texture
    }

    /// `DeleteUnusedTextures`: deletes the textures of the images that only
    /// this helper refers to. The texture goes first, then its image.
    fn delete_unused_textures(&self) {
        let removed: Vec<(Rc<ClientSharedImage>, Rc<SharedImageTexture>)> = {
            let mut textures = self.textures.borrow_mut();
            let mut kept = Vec::with_capacity(textures.len());
            let mut removed = Vec::new();
            for entry in textures.drain(..) {
                // The entry and its texture each hold the image.
                if Rc::strong_count(&entry.0) == 2 {
                    removed.push(entry);
                } else {
                    kept.push(entry);
                }
            }
            *textures = kept;
            removed
        };
        for (image, texture) in removed {
            drop(texture);
            drop(image);
        }
    }
}

/// `gpu::RasterScopedAccess`: a raster or GL access to a SharedImage. It must
/// be ended with `end_access`.
pub struct RasterScopedAccess {
    raster_interface: Rc<dyn InterfaceBase>,
    shared_image: Rc<ClientSharedImage>,
    readonly: bool,
}

impl RasterScopedAccess {
    /// `RasterScopedAccess(raster_interface, shared_image, sync_token, readonly)`.
    ///
    /// # Panics
    ///
    /// Panics if the image lacks the usage of the access.
    fn new(
        raster_interface: Rc<dyn InterfaceBase>,
        shared_image: Rc<ClientSharedImage>,
        sync_token: &SyncToken,
        readonly: bool,
    ) -> Self {
        shared_image.begin_access_for_scope(readonly);
        shared_image.wait_for_scope(raster_interface.as_ref(), sync_token, readonly);
        if readonly {
            let has_read_usage = shared_image.usage().has(SHARED_IMAGE_USAGE_RASTER_READ)
                || shared_image
                    .usage()
                    .has(SHARED_IMAGE_USAGE_RASTER_COPY_SOURCE);
            assert!(has_read_usage);
        } else {
            assert!(shared_image.usage().has(SHARED_IMAGE_USAGE_RASTER_WRITE));
        }
        Self {
            raster_interface,
            shared_image,
            readonly,
        }
    }

    /// `RasterScopedAccess::EndAccess`: ends the access, and returns the token
    /// for it.
    pub fn end_access(self) -> SyncToken {
        self.shared_image.end_access_for_scope(self.readonly);
        self.shared_image
            .gen_for_scope(self.raster_interface.as_ref(), self.readonly)
    }
}

/// The write flags of a WebGPU texture: an access with one of them is not
/// read-only.
const WEBGPU_TEXTURE_WRITE_FLAGS: u64 =
    texture_usage::COPY_DST | texture_usage::RENDER_ATTACHMENT | texture_usage::STORAGE_BINDING;

/// `gpu::WebGPUTextureScopedAccess`: a WebGPU texture of a SharedImage. It
/// must be ended with `end_access`.
pub struct WebGPUTextureScopedAccess {
    webgpu: Option<Rc<dyn WebGPUInterface>>,
    texture: WGPUTexture,
    shared_image: Rc<ClientSharedImage>,
    device_id: u32,
    device_generation: u32,
    texture_id: u32,
    texture_generation: u32,
    needs_present: bool,
    readonly: bool,
}

impl WebGPUTextureScopedAccess {
    /// The constructor of the C++ class: reserves a texture, begins the access,
    /// and associates the mailbox with the texture.
    ///
    /// # Panics
    ///
    /// Panics if the image lacks the WebGPU usage of the access.
    fn new(
        webgpu: Rc<dyn WebGPUInterface>,
        shared_image: Rc<ClientSharedImage>,
        sync_token: &SyncToken,
        device: WGPUDevice,
        desc: &TextureDescriptor,
        usage: u64,
        mailbox_flags: MailboxFlags,
    ) -> Self {
        // If either `desc.usage` or `usage` has a write flag, the access is not
        // read-only.
        let readonly = ((desc.usage | usage) & WEBGPU_TEXTURE_WRITE_FLAGS) == 0;
        if readonly {
            assert!(shared_image.usage().has(SHARED_IMAGE_USAGE_WEBGPU_READ));
        } else {
            assert!(shared_image.usage().has(SHARED_IMAGE_USAGE_WEBGPU_WRITE));
        }

        // Wait on any work that uses the image.
        shared_image.wait_for_scope(webgpu.as_ref(), sync_token, readonly);

        // Produce the texture and inject the image into it.
        let reservation = webgpu.reserve_texture(device, desc);
        shared_image.begin_access_for_scope(readonly);

        // This may fail, because the GL backing cannot produce a Dawn
        // representation.
        webgpu.associate_mailbox(
            reservation.device_id,
            reservation.device_generation,
            reservation.id,
            reservation.generation,
            desc.usage,
            usage,
            &desc.view_formats,
            mailbox_flags,
            shared_image.mailbox(),
        );
        Self {
            webgpu: Some(webgpu),
            texture: reservation.texture,
            shared_image,
            device_id: reservation.device_id,
            device_generation: reservation.device_generation,
            texture_id: reservation.id,
            texture_generation: reservation.generation,
            needs_present: false,
            readonly,
        }
    }

    /// `EndAccess`: dissociates the texture, ends the access, and returns the
    /// token for it.
    ///
    /// # Panics
    ///
    /// Panics if `ClearContext` was called first.
    pub fn end_access(self) -> SyncToken {
        let webgpu = self.webgpu.clone().expect("EndAccess after ClearContext");
        if self.needs_present {
            webgpu.dissociate_mailbox_for_present(
                self.device_id,
                self.device_generation,
                self.texture_id,
                self.texture_generation,
            );
        } else {
            webgpu.dissociate_mailbox(self.texture_id, self.texture_generation);
        }
        self.shared_image.end_access_for_scope(self.readonly);
        self.shared_image
            .gen_for_scope(webgpu.as_ref(), self.readonly)
    }

    /// `SetNeedsPresent`.
    pub fn set_needs_present(&mut self, needs_present: bool) {
        self.needs_present = needs_present;
    }

    /// `texture()`: the WebGPU texture handle.
    pub fn texture(&self) -> WGPUTexture {
        self.texture
    }

    /// `ClearContext`: forgets the interface, which may be lost. The access then
    /// cannot be ended.
    pub fn clear_context(&mut self) {
        self.webgpu = None;
    }
}

/// `gpu::WebGPUBufferScopedAccess`: a WebGPU buffer of a SharedImage. It must
/// be ended with `end_access`.
pub struct WebGPUBufferScopedAccess {
    webgpu: Rc<dyn WebGPUInterface>,
    buffer: WGPUBuffer,
    shared_image: Rc<ClientSharedImage>,
    buffer_id: u32,
    buffer_generation: u32,
}

impl WebGPUBufferScopedAccess {
    /// The constructor of the C++ class.
    fn new(
        webgpu: Rc<dyn WebGPUInterface>,
        shared_image: Rc<ClientSharedImage>,
        sync_token: &SyncToken,
        device: WGPUDevice,
        desc: &BufferDescriptor,
        usage: u64,
        mailbox_flags: MailboxFlags,
    ) -> Self {
        let _ = (usage, mailbox_flags);
        // Wait on any work that uses the buffer.
        shared_image.wait_for_scope(webgpu.as_ref(), sync_token, false);

        let reservation = webgpu.reserve_buffer(device, desc);
        // Storage buffers are the only ones used, and they are read-write.
        shared_image.begin_access_for_scope(false);
        webgpu.associate_mailbox_for_buffer(
            reservation.device_id,
            reservation.device_generation,
            reservation.id,
            reservation.generation,
            desc.usage,
            shared_image.mailbox(),
        );
        Self {
            webgpu,
            buffer: reservation.buffer,
            shared_image,
            buffer_id: reservation.id,
            buffer_generation: reservation.generation,
        }
    }

    /// `EndAccess`: dissociates the buffer, ends the access, and stores the
    /// token for it. The token is verified, so it can be used by another pipe.
    pub fn end_access(self) -> SyncToken {
        self.webgpu
            .dissociate_mailbox_for_buffer(self.buffer_id, self.buffer_generation);
        self.shared_image.end_access_for_scope(false);
        let finished_access_token = self.webgpu.gen_sync_token_chromium();
        self.shared_image
            .store_for_scope(finished_access_token, false)
    }

    /// `buffer()`: the WebGPU buffer handle.
    pub fn buffer(&self) -> WGPUBuffer {
        self.buffer
    }
}

/// `gpu::WebNNScopedAccess`: a WebNN access to a SharedImage. If it is not
/// ended, dropping it ends the access without a token.
pub struct WebNNScopedAccess {
    shared_image: Rc<ClientSharedImage>,
    is_access_ended: bool,
}

impl WebNNScopedAccess {
    /// `WebNNScopedAccess(shared_image)`: begins a write access.
    fn new(shared_image: Rc<ClientSharedImage>) -> Self {
        shared_image.begin_access_for_scope(false);
        Self {
            shared_image,
            is_access_ended: false,
        }
    }

    /// `WebNNScopedAccess::EndAccess`: ends the write access, and stores the
    /// token that `end_access_fn` returns.
    pub fn end_access(mut self, end_access_fn: impl FnOnce() -> SyncToken) -> SyncToken {
        self.is_access_ended = true;
        self.shared_image.end_access_for_scope(false);
        let token = end_access_fn();
        self.shared_image.store_for_scope(token, false)
    }
}

impl Drop for WebNNScopedAccess {
    /// `~WebNNScopedAccess`: ends the access, unless `end_access` did.
    fn drop(&mut self) {
        if !self.is_access_ended {
            self.shared_image.end_access_for_scope(false);
        }
    }
}

#[cfg(test)]
#[path = "client_shared_image/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "client_shared_image/unittest.rs"]
mod unittest;
