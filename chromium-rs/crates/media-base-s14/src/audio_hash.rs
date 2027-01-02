// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_hash.{h,cc}`.
//!
//! A hash of audio samples that is stable for the same audio, and that
//! changes when the samples, their channel order or their bus order change.

use std::f64::consts::PI;

use media_base_s1::audio_bus::AudioBus;

/// Number of entries in the hash, as `std::array<float, 6>`.
const HASH_SIZE: usize = 6;

/// Accumulates a hash of audio samples. See the module documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioHash {
    audio_hash: [f32; HASH_SIZE],
    sample_count: u32,
}

impl Default for AudioHash {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioHash {
    /// Creates a hash with all entries zero and no samples counted.
    pub fn new() -> Self {
        Self {
            audio_hash: [0.0; HASH_SIZE],
            sample_count: 0,
        }
    }

    /// Adds the first `frames` frames of `audio_bus` to the hash. Frames past
    /// the end of a channel are not read.
    pub fn update(&mut self, audio_bus: &AudioBus<'_>, frames: i32) {
        let channel_count = audio_bus.channels().max(0) as u32;
        let frames = frames.max(0) as u32;
        for ch in 0..channel_count {
            let channel = audio_bus.channel(ch as i32);
            let usable = (frames as usize).min(channel.len());
            for i in 0..usable as u32 {
                let sample_index = self.sample_count.wrapping_add(i);
                let hash_index = (sample_index.wrapping_mul(ch + 1) as usize) % HASH_SIZE;
                let Some(&sample) = channel.get(i as usize) else {
                    continue;
                };
                if ch == 0 {
                    // The C++ adds a double to a float, so the sum is formed in
                    // double precision and rounded once.
                    let sine = (2.0 * PI * PI * f64::from(sample_index)).sin();
                    let sum = f64::from(self.audio_hash[hash_index]) + (f64::from(sample) + sine);
                    self.audio_hash[hash_index] = sum as f32;
                } else {
                    self.audio_hash[hash_index] += sample;
                }
            }
        }
        self.sample_count = self.sample_count.wrapping_add(frames);
    }

    /// Returns the hash entries formatted as `%.2f,` each.
    pub fn to_string_form(&self) -> String {
        let mut result = String::new();
        for value in self.audio_hash {
            result.push_str(&format_two_decimals(value));
            result.push(',');
        }
        result
    }

    /// Returns true if every entry of `other`, which is in the form of
    /// `to_string_form`, differs from this hash by at most `tolerance`.
    ///
    /// Each entry is read as the C++ `istream >> float >> char` does. When a
    /// number cannot be read, it counts as zero.
    pub fn is_equivalent(&self, other: &str, tolerance: f64) -> bool {
        // Mirrors an `std::istringstream` with `>> float >> char`: once a read
        // fails, the stream stays failed, no later read moves it, and the
        // value keeps the last value that was set.
        let mut rest = other;
        let mut value = 0.0f32;
        let mut failed = false;
        for &own in &self.audio_hash {
            if !failed {
                match read_float(rest) {
                    Ok((read, remaining)) => {
                        value = read;
                        rest = remaining;
                    }
                    Err(stored) => {
                        value = stored;
                        failed = true;
                    }
                }
            }
            if !failed {
                match skip_one_char(rest) {
                    Some(remaining) => rest = remaining,
                    None => failed = true,
                }
            }
            if (f64::from(own) - f64::from(value)).abs() > tolerance {
                return false;
            }
        }
        true
    }
}

/// Formats `value` like C's `%.2f`, including `nan` and `inf`.
fn format_two_decimals(value: f32) -> String {
    if value.is_nan() {
        // printf prints the sign of a NaN.
        return if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        };
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    format!("{value:.2}")
}

/// Reads a float the way `std::istream >> float` does for the text forms that
/// `to_string_form` writes. Leading whitespace is skipped. Returns the value
/// and the text after the number. A read that fails returns `Err` with the
/// value the stream stores: 0, or the largest float of the sign when the
/// number is too large, as libstdc++ does.
fn read_float(text: &str) -> Result<(f32, &str), f32> {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    if matches!(bytes.first(), Some(b'+') | Some(b'-')) {
        end += 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(|b| b.is_ascii_digit()) {
        end += 1;
    }
    let mut has_digits = end > digits_start;
    if bytes.get(end) == Some(&b'.') {
        let fraction_start = end + 1;
        let mut fraction_end = fraction_start;
        while bytes.get(fraction_end).is_some_and(|b| b.is_ascii_digit()) {
            fraction_end += 1;
        }
        has_digits |= fraction_end > fraction_start;
        if has_digits {
            end = fraction_end;
        }
    }
    if !has_digits {
        return Err(0.0);
    }
    if matches!(bytes.get(end), Some(b'e') | Some(b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+') | Some(b'-')) {
            exponent_end += 1;
        }
        let exponent_digits_start = exponent_end;
        while bytes.get(exponent_end).is_some_and(|b| b.is_ascii_digit()) {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits_start {
            end = exponent_end;
        }
    }
    let rest = trimmed.get(end..).unwrap_or("");
    let value = trimmed
        .get(..end)
        .and_then(|number| number.parse::<f32>().ok())
        .unwrap_or(0.0);
    if value.is_infinite() {
        return Err(if value > 0.0 { f32::MAX } else { -f32::MAX });
    }
    Ok((value, rest))
}

/// Skips whitespace, then reads one character, as `istream >> char` does.
/// Returns the text after that character, or `None` at the end of the text.
fn skip_one_char(text: &str) -> Option<&str> {
    let trimmed = text.trim_start();
    let c = trimmed.chars().next()?;
    Some(trimmed.get(c.len_utf8()..).unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL_COUNT: i32 = 2;
    const FRAME_COUNT: i32 = 1024;

    /// Sine source of `fake_audio_render_callback.h` without the fade-in, which
    /// these tests do not use: each call writes the first channel of the bus
    /// and copies it to the others.
    struct FakeAudioRenderCallback {
        x: f64,
        step: f64,
    }

    impl FakeAudioRenderCallback {
        fn new(step: f64) -> Self {
            Self { x: 0.0, step }
        }

        fn render(&mut self, bus: &mut AudioBus<'_>) {
            let frames = bus.frames() as usize;
            let volume = 1.0f64;
            for i in 0..frames {
                let sample = (2.0 * PI * (self.x + self.step * i as f64)).sin() * volume;
                bus.channel_mut(0)[i] = sample as f32;
            }
            self.x += frames as f64 * self.step;
            for ch in 1..bus.channels() {
                let first: Vec<f32> = bus.channel(0)[..frames].to_vec();
                bus.channel_mut(ch)[..frames].copy_from_slice(&first);
            }
        }
    }

    struct Fixture {
        bus_one: AudioBus<'static>,
        bus_two: AudioBus<'static>,
    }

    fn generate_unique_channels(bus: &mut AudioBus<'static>, fake: &mut FakeAudioRenderCallback) {
        for ch in 0..bus.channels() {
            // Render into a one-channel view of channel `ch`, as the C++ test does.
            let frames = bus.frames() as usize;
            let mut single = AudioBus::create(1, bus.frames());
            single.channel_mut(0)[..frames].copy_from_slice(&bus.channel(ch)[..frames]);
            fake.render(&mut single);
            let rendered = single.channel(0)[..frames].to_vec();
            bus.channel_mut(ch)[..frames].copy_from_slice(&rendered);
        }
    }

    impl Fixture {
        fn new() -> Self {
            let mut fake = FakeAudioRenderCallback::new(0.01);
            let mut bus_one = AudioBus::create(CHANNEL_COUNT, FRAME_COUNT);
            let mut bus_two = AudioBus::create(CHANNEL_COUNT, FRAME_COUNT);
            generate_unique_channels(&mut bus_one, &mut fake);
            generate_unique_channels(&mut bus_two, &mut fake);
            Self { bus_one, bus_two }
        }
    }

    fn hash_of(bus: &AudioBus<'_>) -> String {
        let mut hash = AudioHash::new();
        hash.update(bus, bus.frames());
        hash.to_string_form()
    }

    #[test]
    fn equivalence() {
        let f = Fixture::new();
        let mut hash_one = AudioHash::new();
        hash_one.update(&f.bus_one, f.bus_one.frames());
        let mut hash_two = AudioHash::new();
        hash_two.update(&f.bus_one, f.bus_one.frames());
        assert_eq!(hash_one.to_string_form(), hash_two.to_string_form());
    }

    #[test]
    fn sample_order() {
        let mut f = Fixture::new();
        let original = hash_of(&f.bus_one);
        let (a, b) = (f.bus_one.channel(0)[0], f.bus_one.channel(0)[1]);
        f.bus_one.channel_mut(0)[0] = b;
        f.bus_one.channel_mut(0)[1] = a;
        let swapped = hash_of(&f.bus_one);
        assert_ne!(original, swapped);
    }

    #[test]
    fn channel_order() {
        let f = Fixture::new();
        let original = hash_of(&f.bus_one);
        let channels = f.bus_one.channels();
        let frames = f.bus_one.frames();
        let mut swapped_ch_bus = AudioBus::create(channels, frames);
        for i in (0..channels).rev() {
            let source: Vec<f32> = f.bus_one.channel(i).to_vec();
            swapped_ch_bus
                .channel_mut(channels - (i + 1))
                .copy_from_slice(&source);
        }
        let swapped = hash_of(&swapped_ch_bus);
        assert_ne!(original, swapped);
    }

    #[test]
    fn bus_order() {
        let f = Fixture::new();
        let mut original_hash = AudioHash::new();
        original_hash.update(&f.bus_one, f.bus_one.frames());
        original_hash.update(&f.bus_two, f.bus_two.frames());
        let mut reordered_hash = AudioHash::new();
        reordered_hash.update(&f.bus_two, f.bus_two.frames());
        reordered_hash.update(&f.bus_one, f.bus_one.frames());
        assert_ne!(
            original_hash.to_string_form(),
            reordered_hash.to_string_form()
        );
    }

    #[test]
    fn empty_bus_order() {
        let mut f = Fixture::new();
        f.bus_one.zero();
        f.bus_two.zero();
        let mut one_bus_hash = AudioHash::new();
        one_bus_hash.update(&f.bus_one, f.bus_one.frames());
        let mut two_bus_hash = AudioHash::new();
        two_bus_hash.update(&f.bus_one, f.bus_one.frames());
        two_bus_hash.update(&f.bus_two, f.bus_two.frames());
        assert_ne!(one_bus_hash.to_string_form(), two_bus_hash.to_string_form());
    }

    #[test]
    fn hash_ignores_update_order() {
        let f = Fixture::new();
        let mut full_hash = AudioHash::new();
        full_hash.update(&f.bus_one, f.bus_one.frames());
        let mut half_hash = AudioHash::new();
        half_hash.update(&f.bus_one, f.bus_one.frames() / 2);
        let half_frames = f.bus_one.frames() / 2;
        let channels = f.bus_one.channels();
        let mut half_bus = AudioBus::create(channels, half_frames);
        let half_offset = half_frames as usize;
        for i in 0..channels {
            let source: Vec<f32> = f.bus_one.channel(i)[half_offset..half_offset * 2].to_vec();
            half_bus.channel_mut(i).copy_from_slice(&source);
        }
        half_hash.update(&half_bus, half_bus.frames());
        assert_eq!(full_hash.to_string_form(), half_hash.to_string_form());
    }

    #[test]
    fn verify_similar_hash() {
        let mut f = Fixture::new();
        let mut hash_one = AudioHash::new();
        hash_one.update(&f.bus_one, f.bus_one.frames());
        let frames = f.bus_one.frames();
        let step = (frames / 64) as usize;
        for i in (0..frames as usize).step_by(step) {
            f.bus_one.channel_mut(0)[i] += 0.0001f32;
        }
        let mut hash_two = AudioHash::new();
        hash_two.update(&f.bus_one, f.bus_one.frames());
        assert_eq!(hash_one.to_string_form(), hash_two.to_string_form());
        for i in 0..frames as usize {
            f.bus_one.channel_mut(0)[i] += 0.0001f32;
        }
        let mut hash_three = AudioHash::new();
        hash_three.update(&f.bus_one, f.bus_one.frames());
        assert_ne!(hash_one.to_string_form(), hash_three.to_string_form());
    }

    #[test]
    fn is_equivalent_reads_the_text_form() {
        let mut hash = AudioHash::new();
        hash.audio_hash = [1.0, -0.5, 0.25, 0.0, 2.5, -3.0];
        let text = hash.to_string_form();
        assert_eq!("1.00,-0.50,0.25,0.00,2.50,-3.00,", text);
        assert!(hash.is_equivalent(&text, 0.0));
        assert!(hash.is_equivalent("1.01,-0.50,0.25,0.00,2.50,-3.00,", 0.02));
        assert!(!hash.is_equivalent("1.10,-0.50,0.25,0.00,2.50,-3.00,", 0.02));
    }

    #[test]
    fn is_equivalent_stops_reading_after_a_failed_read() {
        // The stream is failed after the unreadable "x", so the value of
        // the third entry is not read from "5.00" and stays 0.
        let mut hash = AudioHash::new();
        hash.audio_hash = [1.0, 0.0, 5.0, 0.0, 0.0, 0.0];
        assert!(!hash.is_equivalent("1.00,x5.00,0.00,0.00,0.00,", 0.0));
    }

    #[test]
    fn is_equivalent_fails_on_truncated_and_oversized_text() {
        let mut hash = AudioHash::new();
        hash.audio_hash = [1.0, -0.5, 0.25, 0.0, 2.5, -3.0];
        assert!(!hash.is_equivalent("1.00,", 0.0));
        assert!(!hash.is_equivalent("1e39,-0.50,0.25,0.00,2.50,-3.00,", 0.0));
    }

    #[test]
    fn nan_keeps_its_sign_in_text_form() {
        let mut hash = AudioHash::new();
        hash.audio_hash = [f32::NAN, -f32::NAN, 0.0, 0.0, 0.0, 0.0];
        assert!(hash.to_string_form().starts_with("nan,-nan,"));
    }
}
