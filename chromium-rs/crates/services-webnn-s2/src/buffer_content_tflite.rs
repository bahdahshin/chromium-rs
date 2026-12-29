// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/tflite/buffer_content_tflite.{h,cc}`.
//!
//! The content of an `MLTensor` is either a host allocation, or a WebGPU buffer
//! on the device of the context. The WebGPU calls are the [`DawnProcs`] trait. The
//! caller implements it over the Dawn wire client, and the proc table is kept in
//! an `Rc` for as long as the content lives.
//!
//! Differences from the C++:
//! - The host allocation is a `Vec<u8>`. It is not aligned to the tensor
//!   alignment of TFLite (`base::AlignedCalloc`), and it has no XNNPACK padding:
//!   `XNN_EXTRA_BYTES` is taken as zero, because the build flag
//!   `BUILD_TFLITE_WITH_XNNPACK` is not in the source tree.
//! - `AsSpan()` is `as_span()`, and `as_span_mut()` is its mutable form.
//! - A mapped range is copied out of the mapping, so the callbacks get a slice
//!   that is valid for the call only, which the C++ also promises.
//! - The `LOG(ERROR)` lines and the sequence checks are not ported.
//! - The `WGPUBufferUsage` flags are the [`BufferUsage`] struct, and the
//!   `WGPUStringView` labels are `&str`. The numeric values are the trait's
//!   business.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use services_on_device_model_s1::webgpu_context_properties::WebGpuContextProperties;

/// The timeout of [`BufferContent::read_sync`] (`kReadSyncTimeout`): 10 seconds.
pub const READ_SYNC_TIMEOUT_NS: u64 = 10_000_000_000;

/// The padding that XNNPACK needs after a buffer (`XNN_EXTRA_BYTES`). It is
/// zero here, see the module documentation.
pub const XNN_EXTRA_BYTES: usize = 0;

/// The usage flags of a buffer (`WGPUBufferUsage`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferUsage {
    pub map_read: bool,
    pub copy_src: bool,
    pub copy_dst: bool,
    pub storage: bool,
}

/// `WGPUBufferDescriptor`, with the fields that the port uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferDescriptor<'a> {
    pub label: &'a str,
    pub usage: BufferUsage,
    pub size: u64,
    pub mapped_at_creation: bool,
}

/// The limits of a device that the port reads (`WGPULimits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferLimits {
    pub max_buffer_size: u64,
    pub max_storage_buffer_binding_size: u64,
}

/// The status of a map (`WGPUMapAsyncStatus`). Only success is distinguished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapAsyncStatus {
    Success,
    Failed,
}

/// The status of a wait (`WGPUWaitStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitStatus {
    Success,
    TimedOut,
    Other,
}

/// The callback mode of a map (`WGPUCallbackMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackMode {
    /// `WGPUCallbackMode_AllowProcessEvents`: the callback runs from the
    /// event processing of the device.
    AllowProcessEvents,
    /// `WGPUCallbackMode_WaitAnyOnly`: the callback runs only from a wait.
    WaitAnyOnly,
}

/// The Dawn calls that the buffer content makes (`DawnProcTable` and the handles
/// of the wire client). The handles are `Copy`, as the C++ handles are pointers.
pub trait DawnProcs: 'static {
    /// `WGPUDevice`.
    type Device: Copy + PartialEq + 'static;
    /// `WGPUQueue`.
    type Queue: Copy + 'static;
    /// `WGPUBuffer`.
    type Buffer: Copy + 'static;
    /// `WGPUCommandEncoder`.
    type CommandEncoder: Copy + 'static;
    /// `WGPUCommandBuffer`.
    type CommandBuffer: Copy + 'static;
    /// `WGPUAdapter`.
    type Adapter: Copy + 'static;
    /// `WGPUInstance`.
    type Instance: Copy + 'static;
    /// `WGPUFuture`.
    type Future: Copy + 'static;

    /// `deviceGetLimits`. `None` if the call fails.
    fn device_get_limits(&self, device: Self::Device) -> Option<BufferLimits>;
    /// `deviceCreateBuffer`. An allocation that fails gives an error buffer, as in Dawn.
    fn device_create_buffer(
        &self,
        device: Self::Device,
        descriptor: &BufferDescriptor<'_>,
    ) -> Self::Buffer;
    /// `deviceGetQueue`.
    fn device_get_queue(&self, device: Self::Device) -> Self::Queue;
    /// `deviceCreateCommandEncoder`.
    fn device_create_command_encoder(&self, device: Self::Device) -> Self::CommandEncoder;
    /// `deviceGetAdapter`.
    fn device_get_adapter(&self, device: Self::Device) -> Self::Adapter;
    /// `adapterGetInstance`.
    fn adapter_get_instance(&self, adapter: Self::Adapter) -> Self::Instance;
    /// `adapterRelease`.
    fn adapter_release(&self, adapter: Self::Adapter);
    /// `instanceRelease`.
    fn instance_release(&self, instance: Self::Instance);
    /// `bufferDestroy`.
    fn buffer_destroy(&self, buffer: Self::Buffer);
    /// `bufferRelease`.
    fn buffer_release(&self, buffer: Self::Buffer);
    /// `bufferUnmap`.
    fn buffer_unmap(&self, buffer: Self::Buffer);
    /// `queueRelease`.
    fn queue_release(&self, queue: Self::Queue);
    /// `queueWriteBuffer`. The data is copied.
    fn queue_write_buffer(
        &self,
        queue: Self::Queue,
        buffer: Self::Buffer,
        offset: u64,
        data: &[u8],
    );
    /// `queueSubmit`.
    fn queue_submit(&self, queue: Self::Queue, commands: &[Self::CommandBuffer]);
    /// `commandEncoderCopyBufferToBuffer`.
    fn command_encoder_copy_buffer_to_buffer(
        &self,
        encoder: Self::CommandEncoder,
        source: Self::Buffer,
        source_offset: u64,
        destination: Self::Buffer,
        destination_offset: u64,
        size: u64,
    );
    /// `commandEncoderFinish`.
    fn command_encoder_finish(&self, encoder: Self::CommandEncoder) -> Self::CommandBuffer;
    /// `commandEncoderRelease`.
    fn command_encoder_release(&self, encoder: Self::CommandEncoder);
    /// `commandBufferRelease`.
    fn command_buffer_release(&self, commands: Self::CommandBuffer);
    /// `bufferMapAsync` in read mode, from offset zero. `callback` runs once with
    /// the status. The returned future is for [`Self::instance_wait_any`].
    fn buffer_map_read_async(
        &self,
        buffer: Self::Buffer,
        size: u64,
        mode: CallbackMode,
        callback: Box<dyn FnOnce(MapAsyncStatus)>,
    ) -> Self::Future;
    /// `instanceWaitAny` with one future and a timeout in nanoseconds.
    fn instance_wait_any(
        &self,
        instance: Self::Instance,
        future: Self::Future,
        timeout_ns: u64,
    ) -> WaitStatus;
    /// `bufferGetConstMappedRange(buffer, 0, size)`. The bytes are copied out of
    /// the mapping. `None` if the range is not mapped.
    fn buffer_get_const_mapped_range(&self, buffer: Self::Buffer, size: u64) -> Option<Vec<u8>>;
}

/// `ReadyCallback`: gets the bytes of the content and the `done` closure that
/// ends the read. The bytes are empty when the read failed. `done` must run
/// exactly once, on the sequence of the content.
pub type ReadyCallback = Box<dyn FnOnce(&[u8], Box<dyn FnOnce()>)>;

/// `AddPaddingIfNecessary`: the allocation size with the XNNPACK padding.
fn add_padding_if_necessary(size: usize) -> usize {
    size + XNN_EXTRA_BYTES
}

/// `AlignForConverter`: a multiple of eight bytes. The ML Drift converter reads
/// whole slices of four elements, so a buffer of 16-bit elements is read in
/// eight bytes. The padding is zero, since WebGPU zero-initializes buffers. The
/// unsigned addition wraps, as `base::bits::AlignUp` does.
fn align_for_converter(size: usize) -> usize {
    size.wrapping_add(7) & !7
}

/// The state shared between a GPU content and its reads in flight.
struct ReadState<P: DawnProcs> {
    /// Runs the flush of the wire client. It also keeps the Dawn client alive.
    flush: Rc<dyn Fn()>,
    procs: Rc<P>,
    device: P::Device,
    staging_size: usize,
    inner: RefCell<ReadStateInner<P>>,
}

struct ReadStateInner<P: DawnProcs> {
    pending_reads: BTreeMap<u64, PendingRead<P>>,
    next_read_id: u64,
    idle_staging_buffer: Option<P::Buffer>,
}

/// A read whose copy has been submitted, and whose map is in flight, or whose
/// caller has not yet run `done`.
struct PendingRead<P: DawnProcs> {
    staging_buffer: P::Buffer,
    size: usize,
    /// Taken by the map callback, which runs it.
    ready: Option<ReadyCallback>,
}

impl<P: DawnProcs> ReadState<P> {
    fn new(webgpu: &WebGpuContextProperties<P::Device, Rc<P>>, staging_size: usize) -> Self {
        let (Some(flush), Some(procs), Some(device)) = (
            webgpu.webgpu_flush.clone(),
            webgpu.dawn_procs.clone(),
            webgpu.wgpu_device,
        ) else {
            panic!("the WebGPU context properties are not valid");
        };
        Self {
            flush,
            procs,
            device,
            staging_size,
            inner: RefCell::new(ReadStateInner {
                pending_reads: BTreeMap::new(),
                next_read_id: 0,
                idle_staging_buffer: None,
            }),
        }
    }

    /// `BeginRead`: copies `src` into a staging buffer, maps it, and runs `ready`
    /// from the map callback, with the first `size` bytes.
    fn begin_read(
        self: &Rc<Self>,
        src: P::Buffer,
        queue: P::Queue,
        size: usize,
        ready: ReadyCallback,
    ) {
        let staging_buffer = self.take_staging_buffer();
        let read_id = {
            let mut inner = self.inner.borrow_mut();
            let read_id = inner.next_read_id;
            inner.next_read_id += 1;
            inner.pending_reads.insert(
                read_id,
                PendingRead {
                    staging_buffer,
                    size,
                    ready: Some(ready),
                },
            );
            read_id
        };
        self.submit_copy(src, queue, staging_buffer);
        // Dawn runs a map callback exactly once, with a cancelled status if the wire
        // is shut down first, so `complete_read` always frees this.
        let state = Rc::clone(self);
        self.procs.buffer_map_read_async(
            staging_buffer,
            self.staging_size as u64,
            CallbackMode::AllowProcessEvents,
            Box::new(move |status| state.complete_read(read_id, status)),
        );
        (self.flush)();
    }

    /// `ReadSync`: copies the content into `dst`, and blocks until the map is
    /// done, or until [`READ_SYNC_TIMEOUT_NS`] has passed. Returns false on failure.
    fn read_sync(&self, src: P::Buffer, queue: P::Queue, dst: &mut [u8]) -> bool {
        let staging_buffer = self.take_staging_buffer();
        self.submit_copy(src, queue, staging_buffer);
        // The callback can run after this function returns if the wait fails or
        // times out, so it owns a handle to the result.
        let result = Rc::new(Cell::new(MapAsyncStatus::Failed));
        let callback_result = Rc::clone(&result);
        let future = self.procs.buffer_map_read_async(
            staging_buffer,
            self.staging_size as u64,
            CallbackMode::WaitAnyOnly,
            Box::new(move |status| callback_result.set(status)),
        );
        (self.flush)();
        let adapter = self.procs.device_get_adapter(self.device);
        let instance = self.procs.adapter_get_instance(adapter);
        // Waits for the GPU process. The wait is bounded, see the C++ comment.
        let wait_status = self
            .procs
            .instance_wait_any(instance, future, READ_SYNC_TIMEOUT_NS);
        self.procs.instance_release(instance);
        self.procs.adapter_release(adapter);
        let mapped =
            if wait_status == WaitStatus::Success && result.get() == MapAsyncStatus::Success {
                self.procs
                    .buffer_get_const_mapped_range(staging_buffer, self.staging_size as u64)
            } else {
                None
            };
        let Some(mapped) = mapped else {
            self.destroy_staging_buffer(staging_buffer);
            (self.flush)();
            return false;
        };
        // The mapped range is `staging_size` >= `dst.len()` bytes.
        dst.copy_from_slice(&mapped[..dst.len()]);
        self.procs.buffer_unmap(staging_buffer);
        self.keep_staging_buffer(staging_buffer);
        true
    }

    /// `CompleteRead`: runs the `ready` callback of a read whose map is done.
    fn complete_read(self: &Rc<Self>, read_id: u64, status: MapAsyncStatus) {
        let (staging_buffer, size) = {
            let inner = self.inner.borrow();
            match inner.pending_reads.get(&read_id) {
                Some(read) => (read.staging_buffer, read.size),
                None => panic!("the read is not pending"),
            }
        };
        if status != MapAsyncStatus::Success {
            self.fail_read(read_id);
            return;
        }
        let Some(mapped) = self
            .procs
            .buffer_get_const_mapped_range(staging_buffer, self.staging_size as u64)
        else {
            self.fail_read(read_id);
            return;
        };
        // The range stays mapped until the caller has copied out of it and has run
        // `done` on this sequence.
        let ready = {
            let mut inner = self.inner.borrow_mut();
            match inner.pending_reads.get_mut(&read_id) {
                Some(read) => read.ready.take(),
                None => panic!("the read is not pending"),
            }
        };
        if let Some(ready) = ready {
            let state = Rc::clone(self);
            // The mapped range is `staging_size` >= `size` bytes.
            ready(
                &mapped[..size],
                Box::new(move || state.finish_read(read_id)),
            );
        }
    }

    /// `FailRead`: ends a read whose map failed, with no bytes.
    fn fail_read(self: &Rc<Self>, read_id: u64) {
        let (ready, staging_buffer) = {
            let mut inner = self.inner.borrow_mut();
            let Some(mut read) = inner.pending_reads.remove(&read_id) else {
                panic!("the read is not pending");
            };
            (read.ready.take(), read.staging_buffer)
        };
        // The staging buffer may be an error buffer, or one whose map failed. Drop
        // it, so that the next read allocates a fresh one.
        self.destroy_staging_buffer(staging_buffer);
        (self.flush)();
        if let Some(ready) = ready {
            ready(&[], Box::new(|| {}));
        }
    }

    /// `FinishRead`: unmaps the staging buffer of a read that is done.
    fn finish_read(&self, read_id: u64) {
        let staging_buffer = {
            let mut inner = self.inner.borrow_mut();
            match inner.pending_reads.remove(&read_id) {
                Some(read) => read.staging_buffer,
                None => panic!("the read is not pending"),
            }
        };
        self.procs.buffer_unmap(staging_buffer);
        self.keep_staging_buffer(staging_buffer);
    }

    /// `TakeStagingBuffer`: the idle staging buffer, or a new one. Each read in
    /// flight needs its own, since its copy is submitted before any later write.
    fn take_staging_buffer(&self) -> P::Buffer {
        if let Some(staging_buffer) = self.inner.borrow_mut().idle_staging_buffer.take() {
            return staging_buffer;
        }
        self.procs.device_create_buffer(
            self.device,
            &BufferDescriptor {
                label: "webnn-tensor-readback",
                usage: BufferUsage {
                    map_read: true,
                    copy_dst: true,
                    ..BufferUsage::default()
                },
                size: self.staging_size as u64,
                mapped_at_creation: false,
            },
        )
    }

    /// `SubmitCopy`: copies `src` after the work that the queue already holds.
    fn submit_copy(&self, src: P::Buffer, queue: P::Queue, staging_buffer: P::Buffer) {
        let encoder = self.procs.device_create_command_encoder(self.device);
        self.procs.command_encoder_copy_buffer_to_buffer(
            encoder,
            src,
            0,
            staging_buffer,
            0,
            self.staging_size as u64,
        );
        let commands = self.procs.command_encoder_finish(encoder);
        self.procs.queue_submit(queue, &[commands]);
        self.procs.command_buffer_release(commands);
        self.procs.command_encoder_release(encoder);
    }

    /// `KeepStagingBuffer`: keeps an unmapped staging buffer for the next read, or
    /// destroys it if one is already kept.
    fn keep_staging_buffer(&self, staging_buffer: P::Buffer) {
        let kept = {
            let mut inner = self.inner.borrow_mut();
            if inner.idle_staging_buffer.is_none() {
                inner.idle_staging_buffer = Some(staging_buffer);
                true
            } else {
                false
            }
        };
        if !kept {
            self.destroy_staging_buffer(staging_buffer);
        }
    }

    /// `DestroyStagingBuffer`: destroys and releases `staging_buffer`, without a flush.
    fn destroy_staging_buffer(&self, staging_buffer: P::Buffer) {
        self.procs.buffer_destroy(staging_buffer);
        self.procs.buffer_release(staging_buffer);
    }
}

impl<P: DawnProcs> Drop for ReadState<P> {
    /// The destructor destroys the staging buffers, and then flushes.
    fn drop(&mut self) {
        let inner = self.inner.get_mut();
        let pending = std::mem::take(&mut inner.pending_reads);
        let idle = inner.idle_staging_buffer.take();
        for (_, read) in pending {
            self.procs.buffer_destroy(read.staging_buffer);
            self.procs.buffer_release(read.staging_buffer);
        }
        if let Some(staging_buffer) = idle {
            self.procs.buffer_destroy(staging_buffer);
            self.procs.buffer_release(staging_buffer);
        }
        (self.flush)();
    }
}

/// The GPU-resident state of a content.
struct GpuContent<P: DawnProcs> {
    flush: Rc<dyn Fn()>,
    procs: Rc<P>,
    queue: P::Queue,
    buffer: P::Buffer,
    read_state: Rc<ReadState<P>>,
}

/// The storage of a content.
enum Storage<P: DawnProcs> {
    Host(Vec<u8>),
    Gpu(GpuContent<P>),
}

/// `webnn::tflite::BufferContent`: the contents of an `MLTensor`.
pub struct BufferContent<P: DawnProcs> {
    size: usize,
    allocated_size: usize,
    storage: Storage<P>,
}

impl<P: DawnProcs> BufferContent<P> {
    /// `BufferContent(size)`: a host content of `size` zeroed bytes.
    pub fn new(size: usize) -> Self {
        let allocated_size = add_padding_if_necessary(size);
        Self {
            size,
            allocated_size,
            storage: Storage::Host(vec![0; allocated_size]),
        }
    }

    /// `CreateOnWebGpuDevice(size, webgpu)`: a GPU-resident content, of a buffer
    /// with storage and copy usages on the device. It is sized up to a multiple of
    /// eight. Returns `None` if that size is more than the device's buffer or
    /// storage binding limits, in which case the caller keeps the tensor in host
    /// memory.
    ///
    /// # Panics
    ///
    /// Panics if `webgpu` is not valid, as the C++ `CHECK` does.
    pub fn create_on_webgpu_device(
        size: usize,
        webgpu: &WebGpuContextProperties<P::Device, Rc<P>>,
    ) -> Option<Box<Self>> {
        assert!(webgpu.is_valid());
        let (Some(procs), Some(device), Some(flush)) = (
            webgpu.dawn_procs.clone(),
            webgpu.wgpu_device,
            webgpu.webgpu_flush.clone(),
        ) else {
            panic!("the WebGPU context properties are not valid");
        };
        // The Dawn wire client never returns null for a buffer that is not mapped at
        // creation. A buffer over the limits is an error buffer that only fails
        // validation later, so the limits are checked here, and the caller keeps
        // the tensor in host memory instead. ML Drift binds the whole buffer as a
        // storage buffer.
        let allocated_size = align_for_converter(size);
        if allocated_size < size {
            return None;
        }
        let limits = procs.device_get_limits(device)?;
        if allocated_size as u64 > limits.max_buffer_size
            || allocated_size as u64 > limits.max_storage_buffer_binding_size
        {
            return None;
        }
        // A buffer within the limits can still fail to allocate (out of memory). The
        // error only reaches the device's uncaptured error callback, so the tensor is
        // created anyway. Tracked at crbug.com/594841965: Report a failed allocation to the
        // caller.
        let buffer = procs.device_create_buffer(
            device,
            &BufferDescriptor {
                label: "webnn-tensor",
                usage: BufferUsage {
                    storage: true,
                    copy_src: true,
                    copy_dst: true,
                    ..BufferUsage::default()
                },
                size: allocated_size as u64,
                mapped_at_creation: false,
            },
        );
        // The device's singleton queue, released in the destructor.
        let queue = procs.device_get_queue(device);
        let read_state = Rc::new(ReadState::new(webgpu, allocated_size));
        Some(Box::new(Self {
            size,
            allocated_size,
            storage: Storage::Gpu(GpuContent {
                flush,
                procs,
                queue,
                buffer,
                read_state,
            }),
        }))
    }

    /// `IsGpu()`.
    pub fn is_gpu(&self) -> bool {
        matches!(self.storage, Storage::Gpu(_))
    }

    /// `AsSpan()`: the bytes of a host content.
    ///
    /// # Panics
    ///
    /// Panics on a GPU content, as the C++ `CHECK` does.
    pub fn as_span(&self) -> &[u8] {
        match &self.storage {
            Storage::Host(bytes) => &bytes[..self.size],
            Storage::Gpu(_) => panic!("AsSpan() on a GPU content"),
        }
    }

    /// `AsSpan()`, mutable.
    ///
    /// # Panics
    ///
    /// Panics on a GPU content, as the C++ `CHECK` does.
    pub fn as_span_mut(&mut self) -> &mut [u8] {
        let size = self.size;
        match &mut self.storage {
            Storage::Host(bytes) => &mut bytes[..size],
            Storage::Gpu(_) => panic!("AsSpan() on a GPU content"),
        }
    }

    /// `AllocatedSize()`: the host allocation size, or the WebGPU buffer size.
    pub fn allocated_size(&self) -> usize {
        self.allocated_size
    }

    /// `size()`: the packed byte length of the tensor.
    pub fn size(&self) -> usize {
        self.size
    }

    /// `wgpu_buffer()`: the buffer of a GPU content, or `None` for a host content.
    pub fn wgpu_buffer(&self) -> Option<P::Buffer> {
        match &self.storage {
            Storage::Gpu(gpu) => Some(gpu.buffer),
            Storage::Host(_) => None,
        }
    }

    /// `Write(src)`: copies `src`, which is `size()` bytes, into the content.
    ///
    /// # Panics
    ///
    /// Panics if `src` is not `size()` bytes long.
    pub fn write(&mut self, src: &[u8]) {
        assert_eq!(src.len(), self.size);
        let size = self.size;
        match &mut self.storage {
            Storage::Host(bytes) => bytes[..size].copy_from_slice(src),
            Storage::Gpu(gpu) => {
                // Queue writes need a size that is a multiple of four: write the aligned
                // prefix straight from `src`, then the last one to three bytes in a
                // padded word.
                let aligned_size = src.len() - (src.len() % 4);
                if aligned_size > 0 {
                    gpu.procs
                        .queue_write_buffer(gpu.queue, gpu.buffer, 0, &src[..aligned_size]);
                }
                if aligned_size < src.len() {
                    let rest = &src[aligned_size..];
                    let mut tail = [0u8; 4];
                    tail[..rest.len()].copy_from_slice(rest);
                    gpu.procs
                        .queue_write_buffer(gpu.queue, gpu.buffer, aligned_size as u64, &tail);
                }
            }
        }
    }

    /// `BeginRead(ready)`: reads the content without an intermediate copy. For a
    /// host content `ready` runs at once. For a GPU content the read is done later,
    /// and `ready` runs from the map callback. The read observes the content as
    /// of this call, even if a write follows before the map completes.
    pub fn begin_read(&self, ready: ReadyCallback) {
        match &self.storage {
            Storage::Host(_) => ready(self.as_span(), Box::new(|| {})),
            Storage::Gpu(gpu) => {
                let buffer = gpu.buffer;
                let queue = gpu.queue;
                gpu.read_state.begin_read(buffer, queue, self.size, ready);
            }
        }
    }

    /// `ReadSync(dst)`: copies a GPU content into `dst`, which is `size()` bytes,
    /// and blocks until the copy is done. Returns false if that failed.
    ///
    /// # Panics
    ///
    /// Panics on a host content, or if `dst` is not `size()` bytes long.
    pub fn read_sync(&self, dst: &mut [u8]) -> bool {
        assert_eq!(dst.len(), self.size);
        match &self.storage {
            Storage::Gpu(gpu) => gpu.read_state.read_sync(gpu.buffer, gpu.queue, dst),
            Storage::Host(_) => panic!("ReadSync() on a host content"),
        }
    }
}

impl<P: DawnProcs> Drop for BufferContent<P> {
    /// The destructor of a GPU content destroys its buffer, releases the queue
    /// and flushes. Reads in flight keep their own state, and complete as usual.
    fn drop(&mut self) {
        if let Storage::Gpu(gpu) = &self.storage {
            gpu.procs.buffer_destroy(gpu.buffer);
            gpu.procs.buffer_release(gpu.buffer);
            gpu.procs.queue_release(gpu.queue);
            (gpu.flush)();
        }
    }
}
