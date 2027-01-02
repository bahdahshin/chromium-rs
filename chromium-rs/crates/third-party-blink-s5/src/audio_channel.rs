// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/audio/audio_channel.h` and `.cc`.

use components_password_manager_s7::audio_array::AudioFloatArray;
use net_http_s10::vector_math;

/// `AudioChannel`: a buffer of non-interleaved floating-point audio samples,
/// nominally in the range -1.0 to +1.0.
///
/// The samples are either owned, allocated with an `AudioFloatArray`, or
/// external: `set` takes a slice that the caller owns. `'a` is the lifetime of
/// that external slice. A channel that was never set has no samples.
#[derive(Debug)]
pub struct AudioChannel<'a> {
    mem_buffer: AudioFloatArray,
    /// The external storage, if `set` was called and the storage was not
    /// replaced since.
    external: Option<&'a mut [f32]>,
    /// The number of samples in use: the length of the owned or external
    /// storage, possibly made smaller by `resize_smaller`.
    len: usize,
    silent: bool,
}

impl Default for AudioChannel<'_> {
    /// A "blank" audio channel. Call `set` before it is useful.
    fn default() -> Self {
        Self {
            mem_buffer: AudioFloatArray::default(),
            external: None,
            len: 0,
            silent: true,
        }
    }
}

impl<'a> AudioChannel<'a> {
    /// Creates a channel that manages `length` samples.
    ///
    /// # Panics
    ///
    /// Panics if the memory cannot be allocated, as the C++ CHECK does.
    pub fn new(length: u32) -> Self {
        let mut channel = Self::default();
        assert!(
            channel.try_allocate(length),
            "AudioChannel allocation failed"
        );
        channel
    }

    /// Allocates internal storage of `length` samples. On failure the channel
    /// has no samples.
    pub fn try_allocate(&mut self, length: u32) -> bool {
        if !self.mem_buffer.try_allocate(length as usize) {
            self.external = None;
            self.len = 0;
            return false;
        }
        self.external = None;
        self.len = self.mem_buffer.as_span().len();
        self.silent = true;
        true
    }

    /// Uses the caller's storage for the samples. The internal storage is
    /// released.
    pub fn set(&mut self, storage: &'a mut [f32]) {
        // Cleanup managed storage.
        self.mem_buffer = AudioFloatArray::default();
        self.len = storage.len();
        self.external = Some(storage);
        self.silent = false;
    }

    /// The number of sample-frames the channel contains.
    pub fn length(&self) -> u32 {
        self.len as u32
    }

    /// Makes the channel shorter. The data stays in place.
    ///
    /// # Panics
    ///
    /// Panics if `new_length` is larger than the current length, as the C++
    /// `span::first` check does.
    pub fn resize_smaller(&mut self, new_length: u32) {
        let new_length = new_length as usize;
        assert!(new_length <= self.len, "resize_smaller to a larger length");
        self.len = new_length;
    }

    /// The samples, for reading.
    fn data(&self) -> &[f32] {
        let len = self.len;
        match &self.external {
            Some(external) => &external[..len],
            None => &self.mem_buffer.as_span()[..len],
        }
    }

    /// The samples, for writing. Clears the silent flag.
    fn data_mut(&mut self) -> &mut [f32] {
        self.clear_silent_flag();
        let len = self.len;
        match &mut self.external {
            Some(external) => &mut external[..len],
            None => &mut self.mem_buffer.as_span_mut()[..len],
        }
    }

    /// Direct access to the samples. Clears the silent flag.
    pub fn mutable_span(&mut self) -> &mut [f32] {
        self.data_mut()
    }

    /// Direct read access to the samples.
    pub fn span(&self) -> &[f32] {
        self.data()
    }

    /// Zeroes out all samples.
    pub fn zero(&mut self) {
        if !self.silent {
            self.mutable_span().fill(0.0);
            // Set the silent flag after `mutable_span` so that it is not
            // cleared again.
            self.silent = true;
        }
    }

    /// Clears the silent flag.
    pub fn clear_silent_flag(&mut self) {
        self.silent = false;
    }

    pub fn is_silent(&self) -> bool {
        self.silent
    }

    /// Scales all samples by the same amount.
    pub fn scale(&mut self, scale: f32) {
        if self.is_silent() {
            return;
        }
        // In place: each sample is multiplied by `scale`, as `Vsmul` does with
        // the same buffer as source and destination.
        for sample in self.mutable_span() {
            *sample *= scale;
        }
    }

    /// A copy of the samples of the source channel. The source is silent: this
    /// channel is zeroed.
    ///
    /// # Panics
    ///
    /// Panics if the source channel is shorter than this one and not silent,
    /// as the C++ `span::first` check does.
    pub fn copy_from(&mut self, source_channel: &AudioChannel<'_>) {
        let len = self.len;
        debug_assert!(source_channel.len >= len);
        if source_channel.is_silent() {
            self.zero();
        } else {
            let source = source_channel.span();
            assert!(source.len() >= len, "copy_from: source channel too short");
            self.mutable_span().copy_from_slice(&source[..len]);
        }
    }

    /// Copies the frames `start_frame..end_frame` of the source channel.
    ///
    /// # Panics
    ///
    /// Panics if the range does not fit in this channel or in the source, as
    /// the C++ span checks do.
    pub fn copy_from_range(
        &mut self,
        source_channel: &AudioChannel<'_>,
        start_frame: u32,
        end_frame: u32,
    ) {
        debug_assert!(start_frame < end_frame);
        debug_assert!(end_frame as usize <= source_channel.len);
        if source_channel.is_silent() && self.is_silent() {
            return;
        }
        // Check that this channel has enough space.
        let range_length = end_frame.wrapping_sub(start_frame) as usize;
        assert!(range_length <= self.len, "copy_from_range: range too long");
        if source_channel.is_silent() {
            if range_length == self.len {
                self.zero();
            } else {
                self.mutable_span()[..range_length].fill(0.0);
            }
        } else {
            let source = source_channel.span();
            let start = start_frame as usize;
            let end = start
                .checked_add(range_length)
                .filter(|&end| end <= source.len());
            let Some(end) = end else {
                panic!("copy_from_range: range outside the source channel");
            };
            self.mutable_span()[..range_length].copy_from_slice(&source[start..end]);
        }
    }

    /// Adds the samples of the source channel, with unity gain.
    ///
    /// # Panics
    ///
    /// Panics if the source channel is shorter than this one and neither is
    /// silent, as the C++ `span::first` check does.
    pub fn sum_from(&mut self, source_channel: &AudioChannel<'_>) {
        let len = self.len;
        debug_assert!(source_channel.len >= len);
        if source_channel.is_silent() {
            return;
        }
        if self.is_silent() {
            self.copy_from(source_channel);
        } else {
            // In place: each destination sample gets the source sample added,
            // as `Vadd` does when its first input is the destination.
            let source = source_channel.span();
            assert!(source.len() >= len, "sum_from: source channel too short");
            for (dest, src) in self.mutable_span().iter_mut().zip(&source[..len]) {
                *dest += *src;
            }
        }
    }

    /// The maximum absolute value of the samples, for normalization. Silent
    /// channels give 0.
    pub fn max_abs_value(&self) -> f32 {
        if self.is_silent() {
            return 0.0;
        }
        vector_math::vmaxmgv(self.span())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_channel_is_empty_and_silent() {
        let channel = AudioChannel::default();
        assert_eq!(channel.length(), 0);
        assert!(channel.is_silent());
        assert_eq!(channel.max_abs_value(), 0.0);
    }

    #[test]
    fn new_channel_is_silent_and_zero_filled_after_write() {
        let mut channel = AudioChannel::new(4);
        assert_eq!(channel.length(), 4);
        assert!(channel.is_silent());
        channel.mutable_span()[1] = -0.5;
        assert!(!channel.is_silent());
        assert_eq!(channel.max_abs_value(), 0.5);
        channel.zero();
        assert!(channel.is_silent());
        assert_eq!(channel.span(), &[0.0; 4]);
    }

    #[test]
    fn try_allocate_too_large_fails_and_leaves_no_samples() {
        let mut channel = AudioChannel::default();
        assert!(!channel.try_allocate(u32::MAX));
        assert_eq!(channel.length(), 0);
    }

    #[test]
    fn set_uses_external_storage() {
        let mut storage = [1.0_f32, 2.0, 3.0];
        {
            let mut channel = AudioChannel::default();
            channel.set(&mut storage);
            assert_eq!(channel.length(), 3);
            assert!(!channel.is_silent());
            channel.scale(2.0);
            assert_eq!(channel.span(), &[2.0, 4.0, 6.0]);
        }
        assert_eq!(storage, [2.0, 4.0, 6.0]);
    }

    #[test]
    fn resize_smaller_keeps_data() {
        let mut channel = AudioChannel::new(4);
        channel
            .mutable_span()
            .copy_from_slice(&[1.0, 2.0, 3.0, 4.0]);
        channel.resize_smaller(2);
        assert_eq!(channel.length(), 2);
        assert_eq!(channel.span(), &[1.0, 2.0]);
    }

    #[test]
    #[should_panic]
    fn resize_smaller_to_a_larger_length_panics() {
        let mut channel = AudioChannel::new(2);
        channel.resize_smaller(3);
    }

    #[test]
    fn scale_of_silent_channel_does_nothing() {
        let mut channel = AudioChannel::new(2);
        channel.scale(3.0);
        assert!(channel.is_silent());
        assert_eq!(channel.span(), &[0.0, 0.0]);
    }

    #[test]
    fn copy_from_silent_source_zeroes_destination() {
        let mut dest = AudioChannel::new(2);
        dest.mutable_span().copy_from_slice(&[5.0, 6.0]);
        let source = AudioChannel::new(2);
        dest.copy_from(&source);
        assert!(dest.is_silent());
        assert_eq!(dest.span(), &[0.0, 0.0]);
    }

    #[test]
    fn copy_from_copies_samples() {
        let mut dest = AudioChannel::new(3);
        let mut storage = [0.25_f32, 0.5, 0.75];
        let mut source = AudioChannel::default();
        source.set(&mut storage);
        dest.copy_from(&source);
        assert_eq!(dest.span(), &[0.25, 0.5, 0.75]);
    }

    #[test]
    fn copy_from_range_with_silent_source_fills_range() {
        let mut dest = AudioChannel::new(4);
        dest.mutable_span().copy_from_slice(&[1.0, 2.0, 3.0, 4.0]);
        let source = AudioChannel::new(4);
        dest.copy_from_range(&source, 1, 3);
        // The silent fill covers the first `range_length` samples.
        assert_eq!(dest.span(), &[0.0, 0.0, 3.0, 4.0]);
    }

    #[test]
    fn copy_from_range_copies_the_range() {
        let mut dest = AudioChannel::new(2);
        let mut storage = [1.0_f32, 2.0, 3.0, 4.0];
        let mut source = AudioChannel::default();
        source.set(&mut storage);
        dest.copy_from_range(&source, 2, 4);
        assert_eq!(dest.span(), &[3.0, 4.0]);
    }

    #[test]
    fn sum_from_adds_samples() {
        let mut dest = AudioChannel::new(2);
        dest.mutable_span().copy_from_slice(&[1.0, 2.0]);
        let mut storage = [0.5_f32, -1.0];
        let mut source = AudioChannel::default();
        source.set(&mut storage);
        dest.sum_from(&source);
        assert_eq!(dest.span(), &[1.5, 1.0]);
    }

    #[test]
    fn sum_from_silent_destination_copies() {
        let mut dest = AudioChannel::new(2);
        let mut storage = [0.5_f32, -1.0];
        let mut source = AudioChannel::default();
        source.set(&mut storage);
        dest.sum_from(&source);
        assert_eq!(dest.span(), &[0.5, -1.0]);
    }

    #[test]
    fn sum_from_silent_source_does_nothing() {
        let mut dest = AudioChannel::new(2);
        dest.mutable_span().copy_from_slice(&[1.0, 2.0]);
        let source = AudioChannel::new(2);
        dest.sum_from(&source);
        assert_eq!(dest.span(), &[1.0, 2.0]);
    }
}
