// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_pull_fifo.{h,cc}`.
//!
//! A FIFO that pulls audio from a callback in whole blocks and hands out any
//! number of frames per call.

use media_base_s1::audio_bus::AudioBus;

/// Callback that fills the FIFO. It gets the frame delay of the first frame it
/// fills and the bus to fill, which has the FIFO's size.
pub type ReadCb = Box<dyn for<'a> FnMut(i32, &mut AudioBus<'a>)>;

/// Pulls audio into a FIFO of one block. See the module documentation.
pub struct AudioPullFifo {
    read_cb: ReadCb,
    fifo: AudioBus<'static>,
    // Index of the next frame of `fifo` to hand out. Equal to the size of the
    // FIFO when it is empty.
    fifo_index: usize,
}

impl std::fmt::Debug for AudioPullFifo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioPullFifo")
            .field("fifo_index", &self.fifo_index)
            .finish_non_exhaustive()
    }
}

impl AudioPullFifo {
    /// Creates a FIFO of `frames` frames with `channels` channels. `read_cb`
    /// refills it.
    ///
    /// # Panics
    ///
    /// Panics if `frames` is negative, as `checked_cast` does in C++.
    pub fn new(channels: i32, frames: i32, read_cb: ReadCb) -> Self {
        let fifo_index = usize::try_from(frames).ok();
        assert!(fifo_index.is_some(), "CHECK: frames must not be negative");
        Self {
            read_cb,
            fifo: AudioBus::create(channels, frames),
            fifo_index: fifo_index.unwrap_or(0),
        }
    }

    /// Writes `frames_to_consume` frames into `destination`, refilling the FIFO
    /// from the read callback whenever it runs out.
    pub fn consume(&mut self, destination: &mut AudioBus<'_>, frames_to_consume: i32) {
        debug_assert!(frames_to_consume <= destination.frames());
        let mut remaining_frames_to_provide = frames_to_consume;
        let frames_read = self.read_from_fifo(destination, remaining_frames_to_provide, 0);
        let mut write_pos = frames_read;
        remaining_frames_to_provide -= frames_read;
        while remaining_frames_to_provide > 0 {
            debug_assert_eq!(self.fifo_index, self.fifo.frames() as usize);
            self.fifo_index = 0;
            (self.read_cb)(write_pos, &mut self.fifo);
            let frames_read =
                self.read_from_fifo(destination, remaining_frames_to_provide, write_pos);
            write_pos += frames_read;
            remaining_frames_to_provide -= frames_read;
        }
    }

    /// Drops the frames that are buffered.
    pub fn clear(&mut self) {
        self.fifo_index = self.fifo.frames() as usize;
    }

    /// Returns the number of frames the FIFO holds in one block.
    pub fn size_in_frames(&self) -> i32 {
        self.fifo.frames()
    }

    /// Copies up to `frames_to_provide` buffered frames into `destination`,
    /// starting at `write_pos`. Returns the number of frames copied.
    fn read_from_fifo(
        &mut self,
        destination: &mut AudioBus<'_>,
        frames_to_provide: i32,
        write_pos: i32,
    ) -> i32 {
        assert!(frames_to_provide >= 0, "CHECK_GE(frames_to_provide, 0)");
        let frames_in_fifo = (self.fifo.frames() as usize)
            .checked_sub(self.fifo_index)
            .unwrap_or_else(|| panic!("CheckSub: fifo index past the end of the FIFO"));
        let frames = (frames_to_provide as usize).min(frames_in_fifo);
        if frames == 0 {
            return 0;
        }
        let write_pos = usize::try_from(write_pos).unwrap_or(usize::MAX);
        let channels = self.fifo.channels().min(destination.channels());
        for ch in 0..channels {
            let fifo_data = self
                .fifo
                .channel(ch)
                .get(self.fifo_index..self.fifo_index + frames);
            let dest = destination
                .channel_mut(ch)
                .get_mut(write_pos..write_pos + frames);
            match (dest, fifo_data) {
                (Some(dest), Some(fifo_data)) => dest.copy_from_slice(fifo_data),
                _ => panic!("AudioPullFifo: destination frames out of range"),
            }
        }
        self.fifo_index += frames;
        i32::try_from(frames).unwrap_or(i32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    const CHANNELS: i32 = 2;
    const MAX_FRAMES_IN_FIFO: i32 = 2048;

    /// Consumes `frames_to_consume` frames from a fresh FIFO whose source writes
    /// counting values, and checks the values.
    fn consume_test(frames_to_consume: i32) {
        let fill_value = Rc::new(Cell::new(0i32));
        let last_frame_delay = Rc::new(Cell::new(-1i32));
        let source_fill = Rc::clone(&fill_value);
        let source_delay = Rc::clone(&last_frame_delay);
        let read_cb: ReadCb = Box::new(move |frame_delay: i32, audio_bus: &mut AudioBus<'_>| {
            assert!(frame_delay > source_delay.get());
            source_delay.set(frame_delay);
            assert_eq!(audio_bus.channels(), CHANNELS);
            assert_eq!(audio_bus.frames(), MAX_FRAMES_IN_FIFO);
            for ch in 0..audio_bus.channels() {
                let start = source_fill.get();
                for (value, sample) in (start..).zip(audio_bus.channel_mut(ch).iter_mut()) {
                    *sample = value as f32;
                }
            }
            source_fill.set(source_fill.get() + audio_bus.frames());
        });
        let mut pull_fifo = AudioPullFifo::new(CHANNELS, MAX_FRAMES_IN_FIFO, read_cb);
        assert_eq!(MAX_FRAMES_IN_FIFO, pull_fifo.size_in_frames());
        let mut audio_bus = AudioBus::create(CHANNELS, MAX_FRAMES_IN_FIFO);

        pull_fifo.consume(&mut audio_bus, frames_to_consume);
        let count = frames_to_consume as usize;
        for ch in 0..audio_bus.channels() {
            let mut value = 0.0f32;
            for &sample in &audio_bus.channel(ch)[..count] {
                assert!((value - sample).abs() < f32::EPSILON, "channel {ch}");
                value += 1.0;
            }
        }
        assert!(last_frame_delay.get() < audio_bus.frames());
    }

    #[test]
    fn consume() {
        for frames in [544, 512, 512, 512, 512, 2048, 544, 441, 440, 433, 500] {
            consume_test(frames);
        }
    }
}
