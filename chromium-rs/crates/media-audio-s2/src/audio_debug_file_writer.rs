// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/audio_debug_file_writer.h` and `.cc`.
//!
//! The C++ writer posts the file work to a sequenced task runner of the thread
//! pool. Here a worker thread owns the file and does that work, in the order
//! the calls were made. An `AudioBus` is not `Send`, so `write` copies the data
//! to 16 bit interleaved samples on the calling thread, and returns the bus to
//! the pool there. The samples in the file are the same.
//!
//! Dropping the writer waits for the worker, which writes the queued data and
//! then the final header. The C++ does this in a posted deleter.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use media_base_s1::audio_bus::AudioBus;
use media_base_s1::audio_parameters::AudioParameters;
use media_base_s12::audio_sample_types::{SampleTypeTraits, SignedInt16SampleTypeTraits};
use media_base_s15::audio_bus_pool::{AudioBusPool, AudioBusPoolImpl};

/// The number of AudioBuses that should be preallocated on creation.
const PREALLOCATED_AUDIO_BUSES: usize = 100;

/// The maximum number of AudioBuses we should cache at once.
const MAX_CACHED_AUDIO_BUSES: usize = 500;

/// The size of the WAVE header, for 16 bit PCM.
const WAV_HEADER_SIZE: u32 = 44;
const FMT_CHUNK_SIZE: u32 = 16;
/// 4 bytes for ID + 4 bytes for size.
const CHUNK_HEADER_SIZE: u32 = 8;
const WAV_FORMAT_PCM: u16 = 1;
/// We write 16 bit PCM only.
const BYTES_PER_SAMPLE: u16 = 2;

/// Writes audio data to a 16 bit PCM WAVE file used for debugging purposes.
/// The trait is the C++ virtual `Write`, so that tests can replace the writer.
pub trait AudioDebugWriter {
    /// Writes `data` to the file.
    fn write(&self, data: &AudioBus<'_>);
}

/// The C++ `AudioDebugFileWriter::Ptr`.
pub type Ptr = Box<dyn AudioDebugWriter>;

/// Writes audio data to a 16 bit PCM WAVE file used for debugging purposes.
/// It starts writing on create, and stops writing on destruction.
pub struct AudioDebugFileWriter {
    /// Stores AudioBuses to be reused.
    audio_bus_pool: Box<dyn AudioBusPool>,
    /// The queue to the worker that writes the file. `None` when the file is
    /// not valid: then nothing is written.
    sender: Option<Sender<Vec<i16>>>,
    /// The worker, which owns the file.
    worker: Option<JoinHandle<()>>,
}

impl AudioDebugFileWriter {
    /// Number of channels and sample rate are used from `params`, the other
    /// parameters are ignored. The number of channels in the data passed to
    /// write() must match `params`. `file` is `None` when the file is not valid.
    pub fn create(params: &AudioParameters, file: Option<File>) -> Ptr {
        let pool = AudioBusPoolImpl::new(
            params.clone(),
            PREALLOCATED_AUDIO_BUSES,
            MAX_CACHED_AUDIO_BUSES,
        );
        Self::create_with_audio_bus_pool(params, file, Box::new(pool))
    }

    /// Create with a custom AudioBusPool.
    pub fn create_with_audio_bus_pool(
        params: &AudioParameters,
        file: Option<File>,
        audio_bus_pool: Box<dyn AudioBusPool>,
    ) -> Ptr {
        let channels = channels_of(params);
        let sample_rate = sample_rate_of(params);
        let (sender, worker) = match file {
            Some(file) => {
                let (sender, receiver) = mpsc::channel::<Vec<i16>>();
                let worker = thread::spawn(move || {
                    run_worker(file, channels, sample_rate, receiver);
                });
                (Some(sender), Some(worker))
            }
            None => (None, None),
        };
        Box::new(Self {
            audio_bus_pool,
            sender,
            worker,
        })
    }
}

impl AudioDebugWriter for AudioDebugFileWriter {
    fn write(&self, data: &AudioBus<'_>) {
        let mut data_copy = self.audio_bus_pool.get_audio_bus();
        data.copy_to(&mut data_copy);

        // The C++ DoWrite returns here when the file is not valid, and the bus
        // is then not returned to the pool.
        let Some(sender) = &self.sender else {
            return;
        };

        // Convert to 16 bit audio, as the C++ DoWrite does.
        let interleaved = interleave_i16(&data_copy);

        // Cache the AudioBus for later use.
        self.audio_bus_pool.insert_audio_bus(data_copy);

        // The worker exists while this writer exists, so the send succeeds.
        let _ = sender.send(interleaved);
    }
}

impl Drop for AudioDebugFileWriter {
    fn drop(&mut self) {
        // Closing the queue lets the worker write the data that is queued, then
        // the final header. The wait makes the file complete when drop returns.
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn channels_of(params: &AudioParameters) -> u32 {
    params.channels() as u32
}

fn sample_rate_of(params: &AudioParameters) -> u32 {
    params.sample_rate() as u32
}

/// The samples of `bus` as 16 bit signed values, interleaved by frame. The
/// C++ `ToInterleaved<SignedInt16SampleTypeTraits>`.
fn interleave_i16(bus: &AudioBus<'_>) -> Vec<i16> {
    let frames = usize::try_from(bus.frames()).unwrap_or(0);
    let channels = usize::try_from(bus.channels()).unwrap_or(0);
    let mut interleaved = vec![0i16; frames * channels];
    for ch in 0..channels {
        let channel = bus.channel(ch as i32);
        for (frame, &value) in channel.iter().take(frames).enumerate() {
            if let Some(sample) = interleaved.get_mut(frame * channels + ch) {
                *sample = SignedInt16SampleTypeTraits::from_float(value);
            }
        }
    }
    interleaved
}

/// The worker thread. It writes the header, then each block of samples in
/// order, then the header with the final size.
fn run_worker(mut file: File, channels: u32, sample_rate: u32, receiver: mpsc::Receiver<Vec<i16>>) {
    let mut samples: u64 = 0;
    write_header(&mut file, channels, sample_rate, samples);

    while let Ok(data) = receiver.recv() {
        samples = samples.wrapping_add(data.len() as u64);
        let mut bytes = Vec::with_capacity(data.len() * usize::from(BYTES_PER_SAMPLE));
        for sample in data {
            // `interleaved_data_` is little endian, which is what the file has.
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        // The C++ ignores a failed write too.
        let _ = file.write_all(&bytes);
    }

    write_header(&mut file, channels, sample_rate, samples);
}

/// Writes the wave header at the start of the file, then moves the file
/// position past it, so that the following writes do not overwrite it.
fn write_header(file: &mut File, channels: u32, sample_rate: u32, samples: u64) {
    let header = wav_header(channels, sample_rate, samples);
    let _ = file.write_at(&header, 0);
    let _ = file.seek(SeekFrom::Start(u64::from(WAV_HEADER_SIZE)));
}

/// Builds the 44 bytes of the WAVE header for `samples` 16 bit samples.
/// Little endian. The C++ `WriteWavHeader`.
fn wav_header(channels: u32, sample_rate: u32, samples: u64) -> Vec<u8> {
    // The largest payload whose RIFF chunk size still fits in 32 bits.
    const MAX_BYTES_IN_PAYLOAD: u32 = u32::MAX - (WAV_HEADER_SIZE - CHUNK_HEADER_SIZE);
    let bytes_in_payload_64 = samples.wrapping_mul(u64::from(BYTES_PER_SAMPLE));

    // A payload that is too large is clipped to the largest value. All the
    // payload above that count will be interpreted as garbage.
    let bytes_in_payload = if bytes_in_payload_64 > u64::from(MAX_BYTES_IN_PAYLOAD) {
        MAX_BYTES_IN_PAYLOAD
    } else {
        bytes_in_payload_64 as u32
    };
    let block_align = channels.wrapping_mul(u32::from(BYTES_PER_SAMPLE));
    let byte_rate = channels
        .wrapping_mul(sample_rate)
        .wrapping_mul(u32::from(BYTES_PER_SAMPLE));
    // The C++ computes this in 32 bits, where the sum wraps.
    let riff_chunk_size = bytes_in_payload
        .wrapping_add(WAV_HEADER_SIZE)
        .wrapping_sub(CHUNK_HEADER_SIZE);

    let mut header = Vec::with_capacity(WAV_HEADER_SIZE as usize);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff_chunk_size.to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&FMT_CHUNK_SIZE.to_le_bytes());
    header.extend_from_slice(&WAV_FORMAT_PCM.to_le_bytes());
    // The C++ writes the narrower fields with a narrowing conversion.
    header.extend_from_slice(&(channels as u16).to_le_bytes());
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&(block_align as u16).to_le_bytes());
    header.extend_from_slice(&(BYTES_PER_SAMPLE * 8).to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&bytes_in_payload.to_le_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use media_base_s1::audio_parameters::Format;
    use media_base_s1::channel_layout::ChannelLayoutConfig;

    const PCM_ENCODING: u16 = 1;

    /// A pool that returns the bus it was given first, and records the buses
    /// that are inserted. A bus is recognised by the address of its data.
    struct RecordingPool {
        params: AudioParameters,
        next_bus: RefCell<Option<AudioBus<'static>>>,
        inserted: Rc<RefCell<Vec<usize>>>,
        inserts: Rc<Cell<usize>>,
    }

    impl AudioBusPool for RecordingPool {
        fn get_audio_bus(&self) -> AudioBus<'static> {
            if let Some(bus) = self.next_bus.borrow_mut().take() {
                return bus;
            }
            AudioBus::create_for_params(&self.params)
        }

        fn try_get_audio_bus(&self) -> Option<AudioBus<'static>> {
            self.next_bus.borrow_mut().take()
        }

        fn insert_audio_bus(&self, audio_bus: AudioBus<'static>) {
            self.inserts.set(self.inserts.get() + 1);
            self.inserted
                .borrow_mut()
                .push(audio_bus.channel(0).as_ptr() as usize);
        }
    }

    /// Fills `bus` with interleaved 16 bit samples, as the C++ test does with
    /// FromInterleaved.
    fn fill_bus(bus: &mut AudioBus<'_>, interleaved: &[i16]) {
        let channels = bus.channels() as usize;
        let frames = bus.frames() as usize;
        for ch in 0..channels {
            for frame in 0..frames {
                let sample = interleaved.get(frame * channels + ch).copied().unwrap_or(0);
                bus.channel_mut(ch as i32)[frame] = SignedInt16SampleTypeTraits::to_float(sample);
            }
        }
    }

    fn unique_temp_path() -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "audio_debug_file_writer_{}_{}.wav",
            std::process::id(),
            n
        ))
    }

    fn create_file(path: &PathBuf) -> File {
        // The C++ test creates the file, then opens it for writing.
        let _ = std::fs::File::create(path);
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("the test file can be opened for writing")
    }

    fn params_for(channels: ChannelLayoutConfig, sample_rate: i32, frames: i32) -> AudioParameters {
        AudioParameters::new(Format::PcmLinear, channels, sample_rate, frames)
    }

    /// The source samples: equal steps to cover the int16 range of values.
    fn source_samples(count: usize) -> Vec<i16> {
        if count == 0 {
            return Vec::new();
        }
        let step = (0xffffi32 / count as i32) as i16;
        let mut val = i16::MIN;
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(val);
            val = val.wrapping_add(step);
        }
        out
    }

    fn u16_at(bytes: &[u8], at: usize) -> u16 {
        let mut b = [0u8; 2];
        b.copy_from_slice(&bytes[at..at + 2]);
        u16::from_le_bytes(b)
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        let mut b = [0u8; 4];
        b.copy_from_slice(&bytes[at..at + 4]);
        u32::from_le_bytes(b)
    }

    /// Checks the fields of the wave header, as the C++ VerifyHeader does.
    fn verify_header(header: &[u8], params: &AudioParameters, writes: usize, file_length: u64) {
        let block_align = params.channels() as u32 * u32::from(BYTES_PER_SAMPLE);
        let data_size = params.frames_per_buffer() as u32
            * params.channels() as u32
            * writes as u32
            * u32::from(BYTES_PER_SAMPLE);
        assert_eq!(&header[0..4], b"RIFF");
        assert!(file_length > 8);
        assert_eq!(u32_at(header, 4) as u64, file_length - 8);
        assert_eq!(u32_at(header, 4), data_size + WAV_HEADER_SIZE - 8);
        assert_eq!(&header[8..12], b"WAVE");
        assert_eq!(&header[12..16], b"fmt ");
        assert_eq!(u32_at(header, 16), 16);
        assert_eq!(u16_at(header, 20), PCM_ENCODING);
        assert_eq!(u16_at(header, 22) as i32, params.channels());
        assert_eq!(u32_at(header, 24) as i32, params.sample_rate());
        assert_eq!(
            u32_at(header, 28),
            params.sample_rate() as u32 * block_align
        );
        assert_eq!(u16_at(header, 32) as u32, block_align);
        assert_eq!(u16_at(header, 34), BYTES_PER_SAMPLE * 8);
        assert_eq!(&header[36..40], b"data");
        assert_eq!(u32_at(header, 40), data_size);
    }

    /// Writes `writes` buses of `params` to a new file, destroys the writer,
    /// and returns the bytes of the file.
    fn record(params: &AudioParameters, writes: usize) -> (Vec<u8>, Vec<i16>) {
        let path = unique_temp_path();
        let file = create_file(&path);
        let samples_per_buffer = (params.frames_per_buffer() * params.channels()) as usize;
        let source = source_samples(samples_per_buffer * writes);
        {
            let writer = AudioDebugFileWriter::create(params, Some(file));
            let mut remaining: &[i16] = &source;
            for _ in 0..writes {
                let mut bus = AudioBus::create(params.channels(), params.frames_per_buffer());
                let (chunk, rest) = remaining.split_at(samples_per_buffer);
                fill_bus(&mut bus, chunk);
                writer.write(&bus);
                remaining = rest;
            }
        }
        let bytes = std::fs::read(&path).expect("the recording can be read");
        let _ = std::fs::remove_file(&path);
        (bytes, source)
    }

    /// Checks the header and the samples of a recording, as the C++ test does.
    fn verify_recording(bytes: &[u8], params: &AudioParameters, writes: usize, source: &[i16]) {
        assert!(bytes.len() >= WAV_HEADER_SIZE as usize);
        verify_header(&bytes[..44], params, writes, bytes.len() as u64);
        if source.is_empty() {
            return;
        }
        let result: Vec<i16> = bytes[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(result.len(), source.len());
        // Allow mismatch by 1 due to rounding error in int->float->int
        // calculations.
        for (i, (s, r)) in source.iter().zip(result.iter()).enumerate() {
            assert!(
                (i32::from(*s) - i32::from(*r)).abs() <= 1,
                "i = {i} source {s} result {r}"
            );
        }
    }

    #[test]
    fn wav_header_layout() {
        let header = wav_header(2, 48000, 1000);
        assert_eq!(header.len(), 44);
        let params = params_for(ChannelLayoutConfig::stereo(), 48000, 500);
        verify_header(&header, &params, 1, 44 + 2000);
    }

    #[test]
    fn wav_header_clips_large_payload() {
        // 2^31 samples of 2 bytes overflow the RIFF size, so the payload is
        // clipped to the largest value that fits.
        let header = wav_header(1, 8000, 1u64 << 31);
        let max_payload = u32::MAX - 36;
        assert_eq!(u32_at(&header, 40), max_payload);
        assert_eq!(u32_at(&header, 4), max_payload + 36);
    }

    #[test]
    fn wave_recording_matches_format() {
        // The table of the C++ test: channel layout, rate, frames, writes.
        let cases: [(ChannelLayoutConfig, i32, i32, usize); 6] = [
            (ChannelLayoutConfig::mono(), 44100, 44100 / 100, 0),
            (ChannelLayoutConfig::mono(), 44100, 44100 / 100, 1),
            (ChannelLayoutConfig::mono(), 44100, 44100 / 100, 100),
            (ChannelLayoutConfig::mono(), 48000, 48000 / 100, 100),
            (ChannelLayoutConfig::stereo(), 44100, 44100 / 100, 100),
            (ChannelLayoutConfig::stereo(), 48000, 48000 / 100, 1500),
        ];
        for (layout, rate, frames, writes) in cases {
            let params = params_for(layout, rate, frames);
            let (bytes, source) = record(&params, writes);
            verify_recording(&bytes, &params, writes, &source);
        }
    }

    #[test]
    fn should_reuse_audio_buses_with_pool() {
        let params = params_for(ChannelLayoutConfig::mono(), 44100, 441);
        let path = unique_temp_path();
        let file = create_file(&path);

        let inserted = Rc::new(RefCell::new(Vec::new()));
        let inserts = Rc::new(Cell::new(0));
        let reference = AudioBus::create_for_params(&params);
        let reference_address = reference.channel(0).as_ptr() as usize;
        let pool = RecordingPool {
            params: params.clone(),
            next_bus: RefCell::new(Some(reference)),
            inserted: Rc::clone(&inserted),
            inserts: Rc::clone(&inserts),
        };
        let writer =
            AudioDebugFileWriter::create_with_audio_bus_pool(&params, Some(file), Box::new(pool));

        let source = source_samples(441);
        let mut bus = AudioBus::create_for_params(&params);
        fill_bus(&mut bus, &source);
        writer.write(&bus);
        drop(writer);

        // The same bus went back to the pool, once.
        assert_eq!(inserts.get(), 1);
        assert_eq!(inserted.borrow().as_slice(), &[reference_address]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn start_with_invalid_file() {
        let params = params_for(ChannelLayoutConfig::mono(), 44100, 441);
        let inserts = Rc::new(Cell::new(0));
        let pool = RecordingPool {
            params: params.clone(),
            next_bus: RefCell::new(None),
            inserted: Rc::new(RefCell::new(Vec::new())),
            inserts: Rc::clone(&inserts),
        };
        let writer =
            AudioDebugFileWriter::create_with_audio_bus_pool(&params, None, Box::new(pool));

        let source = source_samples(441 * 100);
        for chunk in source.chunks_exact(441) {
            let mut bus = AudioBus::create_for_params(&params);
            fill_bus(&mut bus, chunk);
            writer.write(&bus);
        }
        // Nothing is returned to the pool, as the file is not valid.
        assert_eq!(inserts.get(), 0);
    }

    #[test]
    fn start_stop_start_stop() {
        let params = params_for(ChannelLayoutConfig::mono(), 44100, 441);
        let (bytes1, source1) = record(&params, 100);
        let (bytes2, source2) = record(&params, 100);
        verify_recording(&bytes1, &params, 100, &source1);
        verify_recording(&bytes2, &params, 100, &source2);
    }

    #[test]
    fn deleted_before_recording_finished() {
        // The C++ single thread test: the writer is destroyed while the
        // recording is still queued, and the file is complete afterwards.
        let params = params_for(ChannelLayoutConfig::mono(), 44100, 441);
        let (bytes, source) = record(&params, 100);
        verify_recording(&bytes, &params, 100, &source);
    }

    #[test]
    fn destroy_started() {
        let params = params_for(ChannelLayoutConfig::mono(), 44100, 441);
        let path = unique_temp_path();
        let file = create_file(&path);
        let writer = AudioDebugFileWriter::create(&params, Some(file));
        drop(writer);
        let bytes = std::fs::read(&path).expect("the recording can be read");
        let _ = std::fs::remove_file(&path);
        verify_header(&bytes[..44], &params, 0, bytes.len() as u64);
    }
}
