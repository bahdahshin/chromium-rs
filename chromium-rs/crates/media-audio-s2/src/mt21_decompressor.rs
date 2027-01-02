// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/v4l2/mt21/mt21_decompressor.h` and `.cc`: the
//! decompression of the MT21C pixel format, with one thread for each group of
//! cores.
//!
//! Two calls are not in `std`, so the caller supplies them:
//!  - `sched_setaffinity` is the `ThreadAffinity` trait.
//!  - `libyuv::DetilePlane` is the `PlaneDetiler` trait.
//!
//! The C++ workers share the plane memory of the caller. Safe Rust cannot lend
//! that memory to threads that outlive one call, so each call copies the
//! compressed planes to the workers, and the workers return their detiled
//! regions, which are copied into the output planes. Each worker keeps its own
//! pivot buffer. The output is the same as in the C++, because the pivot
//! regions of the jobs do not overlap.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use media_gpu_s5::mt21_util::{
    bin_subblocks, compute_footer_offset, decompress_subblock_helper, populate_golomb_rice_cache,
    vector_decompress_subblock_helper, GolombRiceTableEntry, MT21UVSubblock, MT21YSubblock,
    Mt21Subblock, GOLOMB_RICE_CACHE_SIZE, MT21_BLOCK_SIZE, MT21_SCRATCH_MEMORY_SIZE,
    MT21_TILE_HEIGHT, MT21_TILE_WIDTH, MT21_UV_FOOTER_ALIGNMENT, MT21_Y_FOOTER_ALIGNMENT,
    NUM_OUTPUT_LANES,
};
use ui_gfx_s1::geometry::size::Size;

/// MT8173 has 2 Cortex A72s and 2 Cortex A53s. The A53s (the little cores) are
/// CPUs 0 and 1, and the A72s (the big cores) are CPUs 2 and 3.
const NUM_LITTLE_THREADS: usize = 2;
const NUM_BIG_THREADS: usize = 2;
const LITTLE_CPUS: [usize; NUM_LITTLE_THREADS] = [0, 1];
const BIG_CPUS: [usize; NUM_BIG_THREADS] = [2, 3];

/// Sets the CPUs that the calling thread may run on. The C++
/// `sched_setaffinity(0, ...)`, which `std` does not have.
pub trait ThreadAffinity: Send + Sync {
    /// Restricts the calling thread to `cpus`.
    fn set_current_thread_affinity(&self, cpus: &[usize]);
}

/// Detiles a plane of tiles into a raster plane. The C++ `libyuv::DetilePlane`,
/// a third-party function. `src` holds the tiles of `tile_height` rows, and
/// `dst` gets the raster rows.
pub trait PlaneDetiler: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn detile_plane(
        &self,
        src: &[u8],
        src_stride: usize,
        dst: &mut [u8],
        dst_stride: usize,
        width: usize,
        height: usize,
        tile_height: usize,
    );
}

/// Rounds `value` up to a multiple of `alignment`. The C++
/// `base::bits::AlignUp`.
fn align_up(value: usize, alignment: usize) -> usize {
    value.div_ceil(alignment) * alignment
}

/// The part of a job that does not change between calls.
#[derive(Clone, Copy, Debug)]
struct JobSpec {
    /// The offset of the job's region in the planes.
    offset: usize,
    width: usize,
    height: usize,
    is_chroma: bool,
}

/// One call's input for a job. `src` is the compressed plane, and the footer
/// starts at `footer_offset`.
struct WorkItem {
    src: Arc<Vec<u8>>,
    footer_offset: usize,
}

/// A thread that decompresses the jobs it is given. The C++
/// `MT21DecompressionJob` and its thread.
struct Worker {
    spec: JobSpec,
    jobs: Option<Sender<WorkItem>>,
    results: Receiver<Vec<u8>>,
    thread: Option<JoinHandle<()>>,
}

/// Everything a worker thread owns or shares.
struct WorkerContext {
    spec: JobSpec,
    cpus: Vec<usize>,
    affinity: Arc<dyn ThreadAffinity>,
    symbol_cache: Arc<Vec<GolombRiceTableEntry>>,
    detiler: Arc<dyn PlaneDetiler>,
    pivot_size: usize,
}

/// Copies up to `len` bytes of `src`, as the C++ passes a buffer of that size.
fn copy_prefix(src: &[u8], len: usize) -> Vec<u8> {
    src.get(..len.min(src.len())).unwrap_or(&[]).to_vec()
}

/// Writes the bytes of a passthrough subblock into the output. The C++
/// `memcpy` of a subblock that is stored without compression.
fn copy_passthrough<'a, T: Mt21Subblock<'a>>(subblock: &T, out: &mut [u8]) {
    let src = subblock.src();
    let dest = subblock.dest();
    let len = subblock.len();
    if let Some(dst) = out.get_mut(dest..dest.saturating_add(len)) {
        for (i, byte) in dst.iter_mut().enumerate() {
            *byte = src.get(i).copied().unwrap_or(0);
        }
    }
}

/// The C++ `MT21ToMM21<T>`: decompresses the subblocks of a plane into `pivot`,
/// in MM21 tile order, starting at `start_offset`.
fn mt21_to_mm21<'a, T: Mt21Subblock<'a>>(
    src: &'a [u8],
    footer: &[u8],
    pivot: &mut [u8],
    start_offset: usize,
    width: usize,
    height: usize,
    symbol_cache: &[GolombRiceTableEntry],
) {
    let mut subblock_bins: [Vec<T>; 2] = [Vec::new(), Vec::new()];
    let mut scratch = [0u8; MT21_SCRATCH_MEMORY_SIZE];

    let mut block_offset = 0;
    while block_offset < width * height {
        bin_subblocks::<T>(
            src,
            footer,
            0,
            block_offset + start_offset,
            &mut subblock_bins,
        );
        block_offset += MT21_BLOCK_SIZE;
    }

    // Handle high-entropy passthrough subblocks.
    for subblock in &subblock_bins[1] {
        copy_passthrough(subblock, pivot);
    }

    // Vector decompress as many blocks as possible.
    let bins = &subblock_bins[0];
    let mut i = 0;
    while i + NUM_OUTPUT_LANES - 1 < bins.len() {
        vector_decompress_subblock_helper(bins, i, &mut scratch, pivot);
        i += NUM_OUTPUT_LANES;
    }
    // Scalar decompress the remainder.
    while let Some(subblock) = bins.get(i) {
        decompress_subblock_helper(*subblock, symbol_cache, pivot);
        i += 1;
    }
}

/// Decompresses one job into its pivot, and detiles the region. The C++
/// `DecompressAndDetile`. The result is the raster region of the job.
fn decompress_and_detile(
    spec: &JobSpec,
    src: &[u8],
    footer: &[u8],
    pivot: &mut [u8],
    symbol_cache: &[GolombRiceTableEntry],
    detiler: &dyn PlaneDetiler,
) -> Vec<u8> {
    if spec.is_chroma {
        mt21_to_mm21::<MT21UVSubblock<'_>>(
            src,
            footer,
            pivot,
            spec.offset,
            spec.width,
            spec.height,
            symbol_cache,
        );
    } else {
        mt21_to_mm21::<MT21YSubblock<'_>>(
            src,
            footer,
            pivot,
            spec.offset,
            spec.width,
            spec.height,
            symbol_cache,
        );
    }

    let tile_height = if spec.is_chroma {
        MT21_TILE_HEIGHT / 2
    } else {
        MT21_TILE_HEIGHT
    };
    let mut region = vec![0u8; spec.width * spec.height];
    let pivot_region = pivot.get(spec.offset..).unwrap_or(&[]);
    detiler.detile_plane(
        pivot_region,
        spec.width,
        &mut region,
        spec.width,
        spec.width,
        spec.height,
        tile_height,
    );
    region
}

/// The body of a worker thread. It runs until its job queue is closed. The
/// C++ `MT21WorkerEntry`.
fn worker_main(context: WorkerContext, jobs: Receiver<WorkItem>, results: Sender<Vec<u8>>) {
    context.affinity.set_current_thread_affinity(&context.cpus);
    let mut pivot = vec![0u8; context.pivot_size];

    for item in jobs {
        let footer = item.src.get(item.footer_offset..).unwrap_or(&[]);
        let region = decompress_and_detile(
            &context.spec,
            &item.src,
            footer,
            &mut pivot,
            &context.symbol_cache,
            context.detiler.as_ref(),
        );
        if results.send(region).is_err() {
            break;
        }
    }
}

impl Worker {
    /// Starts a thread that runs the job of `spec`.
    fn start(
        spec: JobSpec,
        cpus: &[usize],
        affinity: Arc<dyn ThreadAffinity>,
        symbol_cache: Arc<Vec<GolombRiceTableEntry>>,
        detiler: Arc<dyn PlaneDetiler>,
        pivot_size: usize,
    ) -> Self {
        let (job_sender, job_receiver) = mpsc::channel::<WorkItem>();
        let (result_sender, result_receiver) = mpsc::channel::<Vec<u8>>();
        let context = WorkerContext {
            spec,
            cpus: cpus.to_vec(),
            affinity,
            symbol_cache,
            detiler,
            pivot_size,
        };
        let thread = thread::spawn(move || worker_main(context, job_receiver, result_sender));
        Self {
            spec,
            jobs: Some(job_sender),
            results: result_receiver,
            thread: Some(thread),
        }
    }

    /// Gives the worker the next input. A worker that has stopped does not
    /// take it.
    fn start_job(&self, item: WorkItem) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(item);
        }
    }
}

/// The decompressor for MT21C frames of one resolution. It keeps its threads
/// alive between calls, as the C++ does.
pub struct MT21Decompressor {
    /// The worker threads for the luma plane (the big cores), then for the
    /// chroma plane (the little cores).
    big_core_workers: Vec<Worker>,
    little_core_workers: Vec<Worker>,
    /// The resolution, aligned to the tiles.
    aligned_width: usize,
    aligned_height: usize,
}

impl MT21Decompressor {
    /// Creates the decompressor for `resolution`, and starts its threads. Each
    /// thread is restricted with `affinity` to its group of cores.
    pub fn new(
        resolution: Size,
        affinity: Arc<dyn ThreadAffinity>,
        detiler: Arc<dyn PlaneDetiler>,
    ) -> Self {
        let width = usize::try_from(resolution.width()).unwrap_or(0);
        let height = usize::try_from(resolution.height()).unwrap_or(0);
        let aligned_width = align_up(width, MT21_TILE_WIDTH);
        let aligned_height = align_up(height, MT21_TILE_HEIGHT);
        let aligned_area = aligned_width * aligned_height;

        let symbol_cache = {
            let mut cache = vec![GolombRiceTableEntry::default(); GOLOMB_RICE_CACHE_SIZE];
            populate_golomb_rice_cache(&mut cache);
            Arc::new(cache)
        };

        // Experimental evidence shows that A53s decompress MT21 blocks at about
        // half the speed of A72s. This conveniently means that if split the
        // chroma plane between the A53s and the luma plane between the A72s, we
        // should perfectly balance the load.
        let uv_split_height = align_up(aligned_height / 2 / 2, MT21_TILE_HEIGHT / 2);
        let uv_split_offset = uv_split_height * aligned_width;
        let little_specs = [
            JobSpec {
                offset: 0,
                width: aligned_width,
                height: uv_split_height,
                is_chroma: true,
            },
            JobSpec {
                offset: uv_split_offset,
                width: aligned_width,
                height: (aligned_height / 2).saturating_sub(uv_split_height),
                is_chroma: true,
            },
        ];

        let y_split_height = align_up(aligned_height / 2, MT21_TILE_HEIGHT);
        let y_split_offset = y_split_height * aligned_width;
        let big_specs = [
            JobSpec {
                offset: 0,
                width: aligned_width,
                height: y_split_height,
                is_chroma: false,
            },
            JobSpec {
                offset: y_split_offset,
                width: aligned_width,
                height: aligned_height.saturating_sub(y_split_height),
                is_chroma: false,
            },
        ];

        let big_core_workers = big_specs
            .iter()
            .take(NUM_BIG_THREADS)
            .map(|&spec| {
                Worker::start(
                    spec,
                    &BIG_CPUS,
                    Arc::clone(&affinity),
                    Arc::clone(&symbol_cache),
                    Arc::clone(&detiler),
                    aligned_area,
                )
            })
            .collect();
        let little_core_workers = little_specs
            .iter()
            .take(NUM_LITTLE_THREADS)
            .map(|&spec| {
                Worker::start(
                    spec,
                    &LITTLE_CPUS,
                    Arc::clone(&affinity),
                    Arc::clone(&symbol_cache),
                    Arc::clone(&detiler),
                    aligned_area,
                )
            })
            .collect();

        Self {
            big_core_workers,
            little_core_workers,
            aligned_width,
            aligned_height,
        }
    }

    /// Decompresses the MT21C luma plane `src_y` and chroma plane `src_uv` into
    /// the NV12 planes `dest_y` and `dest_uv`. `y_buf_size` and `uv_buf_size`
    /// are the sizes of the two compressed planes, which locate their footers.
    pub fn mt21_to_nv12(
        &self,
        src_y: &[u8],
        src_uv: &[u8],
        y_buf_size: usize,
        uv_buf_size: usize,
        dest_y: &mut [u8],
        dest_uv: &mut [u8],
    ) {
        let aligned_area = self.aligned_width * self.aligned_height;
        let y_footer = compute_footer_offset(aligned_area, y_buf_size, MT21_Y_FOOTER_ALIGNMENT);
        let uv_footer =
            compute_footer_offset(aligned_area / 2, uv_buf_size, MT21_UV_FOOTER_ALIGNMENT);
        let y_src = Arc::new(copy_prefix(src_y, y_buf_size));
        let uv_src = Arc::new(copy_prefix(src_uv, uv_buf_size));

        // Start little core jobs.
        for worker in &self.little_core_workers {
            worker.start_job(WorkItem {
                src: Arc::clone(&uv_src),
                footer_offset: uv_footer,
            });
        }

        // Start big core jobs.
        for worker in &self.big_core_workers {
            worker.start_job(WorkItem {
                src: Arc::clone(&y_src),
                footer_offset: y_footer,
            });
        }

        // Wait for everything to finish, and copy each region to its place.
        for worker in &self.little_core_workers {
            copy_region(worker, dest_uv);
        }
        for worker in &self.big_core_workers {
            copy_region(worker, dest_y);
        }
    }
}

/// Receives the result of `worker` and copies it to its offset in `dest`.
fn copy_region(worker: &Worker, dest: &mut [u8]) {
    let Ok(region) = worker.results.recv() else {
        return;
    };
    if let Some(out) = dest.get_mut(worker.spec.offset..worker.spec.offset + region.len()) {
        out.copy_from_slice(&region);
    }
}

impl Drop for MT21Decompressor {
    fn drop(&mut self) {
        // Closing the job queues ends the threads, as the C++ sets
        // should_shutdown_ and signals every job.
        for worker in self
            .little_core_workers
            .iter_mut()
            .chain(self.big_core_workers.iter_mut())
        {
            worker.jobs.take();
        }
        for worker in self
            .little_core_workers
            .iter_mut()
            .chain(self.big_core_workers.iter_mut())
        {
            if let Some(thread) = worker.thread.take() {
                let _ = thread.join();
            }
        }
    }
}
