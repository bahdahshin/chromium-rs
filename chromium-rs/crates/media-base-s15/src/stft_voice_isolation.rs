// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/voice_isolation/stft_voice_isolation.{h,cc}`.
//!
//! The C++ code runs pffft, a real FFT in ordered mode. pffft is a third-party
//! library with no crate here, so the FFT is the trait [`RealFft`], which the
//! caller supplies through a [`RealFftFactory`]. Everything around it (the
//! Hann windows, the overlap-add, the delay and the wrapping of the inner
//! component) is ported here.

use chromium_base::time::TimeDelta;
use media_base_s14::voice_isolation_component::VoiceIsolationComponent;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

/// A real FFT in the ordered layout of pffft (`pffft_transform_ordered`).
///
/// `input` and `output` both hold `fft_size` samples. The spectrum of
/// `forward` is stored in the FFTPACK order: `r0, r1, i1, r2, i2, ...,
/// r(N/2-1), i(N/2-1), r(N/2)`. `backward` takes that order, and it is not
/// scaled, as in pffft: a forward followed by a backward gives `N` times the
/// input.
pub trait RealFft {
    /// Forward transform of `input` into `output`.
    fn forward(&mut self, input: &[f32], output: &mut [f32]);

    /// Unscaled inverse transform of the ordered spectrum `input` into
    /// `output`.
    fn backward(&mut self, input: &[f32], output: &mut [f32]);
}

/// Creates the [`RealFft`] of a size. It stands in for `pffft_new_setup`.
pub trait RealFftFactory {
    /// Creates a real FFT of `fft_size` samples.
    fn create(&self, fft_size: usize) -> Box<dyn RealFft>;
}

/// Creates a VoiceIsolation that accepts a wave signal and transforms it using
/// the Fourier transform. The size of the DFT is equal to the number of input
/// frames. It performs two STFT operations with a hop size of half the input
/// size. The second half of the previous call is cached.
pub struct StftVoiceIsolation {
    fft_size: usize,
    internal_voice_isolation: Box<dyn VoiceIsolationComponent>,
    windowed_fft: WindowedFft,
    internal_input_buffer: Vec<f32>,
    internal_output_buffer: Vec<f32>,
}

impl StftVoiceIsolation {
    /// Wraps `internal_voice_isolation`. Its frame holds two STFTs of
    /// `fft_size` samples each, so `fft_size` is half of its frame size.
    ///
    /// # Panics
    ///
    /// Panics if the FFT size is not valid for [`WindowedFft::new`], or if it
    /// is zero.
    pub fn new(
        internal_voice_isolation: Box<dyn VoiceIsolationComponent>,
        fft_factory: &dyn RealFftFactory,
    ) -> Self {
        let fft_size = internal_voice_isolation.frame_size() / 2;
        let windowed_fft = WindowedFft::new(fft_size, fft_factory);
        let internal_frame_size = internal_voice_isolation.frame_size();
        assert!(fft_size > 0, "the FFT size must be greater than zero");
        Self {
            fft_size,
            internal_voice_isolation,
            windowed_fft,
            internal_input_buffer: vec![0.0; internal_frame_size],
            internal_output_buffer: vec![0.0; internal_frame_size],
        }
    }

    /// Processes one frame of `waveform_input` into `waveform_output`. Returns
    /// the noise power that the inner component reports, if it gives one.
    ///
    /// # Panics
    ///
    /// Panics if either slice is not [`Self::frame_size`] long.
    pub fn process_audio(
        &mut self,
        waveform_input: &[f32],
        waveform_output: &mut [f32],
    ) -> Option<f64> {
        assert_eq!(waveform_input.len(), self.frame_size());
        assert_eq!(waveform_output.len(), self.frame_size());

        self.windowed_fft
            .forward_transform(waveform_input, &mut self.internal_input_buffer);

        let noise_power = self.internal_voice_isolation.process_audio(
            &self.internal_input_buffer,
            &mut self.internal_output_buffer,
        );

        self.windowed_fft
            .inverse_transform(&self.internal_output_buffer, waveform_output);
        noise_power
    }

    /// Returns the number of samples per frame.
    pub fn frame_size(&self) -> usize {
        self.fft_size
    }

    /// Returns the number of frames per second of the inner component.
    pub fn frames_per_second(&self) -> usize {
        self.internal_voice_isolation.frames_per_second()
    }

    /// Clears the STFT state and the buffers of the inner component.
    pub fn clear_buffers(&mut self) {
        self.windowed_fft.clear();
        self.internal_voice_isolation.clear_buffers();
    }

    /// Returns the delay of the inner component plus the delay of the STFT.
    pub fn algorithmic_delay(&self) -> TimeDelta {
        self.internal_voice_isolation.algorithmic_delay()
            + AudioTimestampHelper::frames_to_time(
                self.windowed_fft.delay_frames() as i64,
                (self.frame_size() * self.frames_per_second()) as f64,
            )
    }
}

/// Class to compute two consecutive STFTs of fft_size with a hop size of
/// fft_size / 2. It uses a Hann window with the same size of the FFT and
/// introduces an algorithmic delay of fft_size / 2 samples (zero-padding) to
/// reconstruct the signal in time domain.
pub struct WindowedFft {
    fft_size: usize,
    fft_window: Vec<f32>,
    inv_fft_window: Vec<f32>,
    forward_buffer: Vec<f32>,
    temp_buffer: Vec<f32>,
    inverse_buffer: Vec<f32>,
    fft: Box<dyn RealFft>,
}

impl WindowedFft {
    /// Creates the windows and the buffers for `fft_size` samples. The FFT of
    /// that size comes from `fft_factory`.
    ///
    /// # Panics
    ///
    /// Panics if `fft_size` is less than 2 or odd (the Hann window).
    pub fn new(fft_size: usize, fft_factory: &dyn RealFftFactory) -> Self {
        let fft_window = compute_hann_window(fft_size);
        let inv_fft_window = compute_inv_hann_window(&fft_window);
        Self {
            fft_size,
            fft_window,
            inv_fft_window,
            forward_buffer: vec![0.0; fft_size],
            temp_buffer: vec![0.0; fft_size],
            inverse_buffer: vec![0.0; fft_size / 2],
            fft: fft_factory.create(fft_size),
        }
    }

    /// Transforms `input_audio` (`fft_size` samples) into `output_dfts` (two
    /// spectra of `fft_size` values each).
    ///
    /// # Panics
    ///
    /// Panics if the lengths are not `fft_size` and `2 * fft_size`.
    pub fn forward_transform(&mut self, input_audio: &[f32], output_dfts: &mut [f32]) {
        let n = self.fft_size;
        let half = n / 2;
        assert_eq!(input_audio.len(), n);
        assert_eq!(output_dfts.len(), 2 * n);

        // First hop: apply the second half of the window to the first half of
        // the input audio and store it in the second half of `forward_buffer`.
        // Then run the forward FFT and write into the first half of `output_dfts`.
        multiply(
            &input_audio[..half],
            &self.fft_window[half..n],
            &mut self.forward_buffer[half..n],
        );
        self.fft
            .forward(&self.forward_buffer, &mut self.temp_buffer);
        output_dfts[..n].copy_from_slice(&self.temp_buffer);

        // Second hop: apply the full window to `input_audio` in `forward_buffer`,
        // then run the forward FFT and write into the second half of `output_dfts`.
        multiply(input_audio, &self.fft_window, &mut self.forward_buffer);
        self.fft
            .forward(&self.forward_buffer, &mut self.temp_buffer);
        output_dfts[n..].copy_from_slice(&self.temp_buffer);

        // Prepare buffer for next call.
        multiply(
            &input_audio[half..],
            &self.fft_window[..half],
            &mut self.forward_buffer[..half],
        );
    }

    /// Inverts the two spectra `input_dfts` into `output_audio` (`fft_size`
    /// samples), overlap-adding with the previous call.
    ///
    /// # Panics
    ///
    /// Panics if the lengths are not `2 * fft_size` and `fft_size`.
    pub fn inverse_transform(&mut self, input_dfts: &[f32], output_audio: &mut [f32]) {
        let n = self.fft_size;
        let half = n / 2;
        assert_eq!(input_dfts.len(), 2 * n);
        assert_eq!(output_audio.len(), n);
        assert_eq!(self.inv_fft_window.len(), n);

        let inverse_fft_size = 1.0f32 / (n as f32);
        let apply_window = |a: f32, b: f32| a * b * inverse_fft_size;

        // Copy output from last call into output audio.
        output_audio[..half].copy_from_slice(&self.inverse_buffer);

        // First hop: compute the first inverse FFT, accumulate the windowed first
        // half into the first half of `output_audio`, and write the windowed second
        // half into the second half of `output_audio`.
        self.fft.backward(&input_dfts[..n], &mut self.temp_buffer);
        {
            let (out_first, out_second) = output_audio.split_at_mut(half);
            accumulate(
                &self.temp_buffer[..half],
                &self.inv_fft_window[..half],
                out_first,
                apply_window,
            );
            transform2(
                &self.temp_buffer[half..],
                &self.inv_fft_window[half..],
                out_second,
                apply_window,
            );
        }

        // Second hop: compute the second inverse FFT and accumulate the windowed
        // first half into the second half of `output_audio`.
        self.fft.backward(&input_dfts[n..], &mut self.temp_buffer);
        accumulate(
            &self.temp_buffer[..half],
            &self.inv_fft_window[..half],
            &mut output_audio[half..],
            apply_window,
        );

        // Keep the last half output for the next call.
        transform2(
            &self.temp_buffer[half..],
            &self.inv_fft_window[half..],
            &mut self.inverse_buffer,
            apply_window,
        );
    }

    /// Clears the internal state.
    pub fn clear(&mut self) {
        self.forward_buffer.fill(0.0);
        self.temp_buffer.fill(0.0);
        self.inverse_buffer.fill(0.0);
    }

    /// Returns the number of frames of delay, which is half the FFT size.
    pub fn delay_frames(&self) -> usize {
        self.fft_size / 2
    }

    /// Returns the periodic Hann window of the forward transform.
    pub fn fft_window_for_testing(&self) -> &[f32] {
        &self.fft_window
    }

    /// Returns the window of the inverse transform.
    pub fn inv_fft_window_for_testing(&self) -> &[f32] {
        &self.inv_fft_window
    }
}

/// `transform` of the C++ code with two inputs: `output[i] = op(a[i], b[i])`.
///
/// # Panics
///
/// Panics if the three lengths differ.
fn transform2(a: &[f32], b: &[f32], output: &mut [f32], op: impl Fn(f32, f32) -> f32) {
    assert_eq!(a.len(), b.len());
    assert_eq!(b.len(), output.len());
    for ((out, &x), &y) in output.iter_mut().zip(a).zip(b) {
        *out = op(x, y);
    }
}

/// `transform` of the C++ code with two inputs and the output as the third
/// operand: `output[i] = op(a[i], b[i], output[i])`.
///
/// # Panics
///
/// Panics if the three lengths differ.
fn accumulate(a: &[f32], b: &[f32], output: &mut [f32], op: impl Fn(f32, f32) -> f32) {
    assert_eq!(a.len(), b.len());
    assert_eq!(b.len(), output.len());
    for ((out, &x), &y) in output.iter_mut().zip(a).zip(b) {
        *out += op(x, y);
    }
}

/// `apply_window` of the forward transform: the product of the two operands.
fn multiply(a: &[f32], b: &[f32], output: &mut [f32]) {
    transform2(a, b, output, |x, y| x * y);
}

/// `ComputeHannWindow`: the periodic Hann window `w[n] = sin^2(pi * n / N)`,
/// with `w[0] = 0` and `w[N/2] = 1`. Only the first half is evaluated, and
/// the second half is mirrored.
///
/// # Panics
///
/// Panics if `window_size` is less than 2 or odd.
fn compute_hann_window(window_size: usize) -> Vec<f32> {
    assert!(window_size >= 2, "the window must have at least 2 samples");
    assert_eq!(window_size % 2, 0, "the window size must be even");
    let mut window = vec![0.0f32; window_size];
    let n_total = window_size as f64;

    let half_window_size = window_size / 2;
    window[0] = 0.0;
    window[half_window_size] = 1.0;
    for n in 1..half_window_size {
        let s = (std::f64::consts::PI * n as f64 / n_total).sin();
        let value = (s * s) as f32;
        window[n] = value;
        window[window_size - n] = value;
    }
    window
}

/// `ComputeInvHannWindow`: the inverse of the weighted overlap-add window.
/// The squares are computed in `f32` and summed in `f64`, as in the C++ code.
fn compute_inv_hann_window(window: &[f32]) -> Vec<f32> {
    let mut inv_window = vec![0.0f32; window.len()];
    let half_window_size = window.len() / 2;
    for i in 0..half_window_size {
        let square_1 = (window[i] * window[i]) as f64;
        let square_2 = (window[half_window_size + i] * window[half_window_size + i]) as f64;
        let sum_of_squares = square_1 + square_2;
        inv_window[i] = (window[i] as f64 / sum_of_squares) as f32;
        inv_window[half_window_size + i] =
            (window[half_window_size + i] as f64 / sum_of_squares) as f32;
    }
    inv_window
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    /// A DFT in `f64` with the ordered layout of pffft. It stands in for pffft,
    /// which the tests cannot link. Its backward transform is unscaled, as
    /// pffft's is.
    struct NaiveFft {
        n: usize,
        cos: Vec<f64>,
        sin: Vec<f64>,
    }

    impl NaiveFft {
        fn new(n: usize) -> Self {
            let (cos, sin) = (0..n)
                .map(|m| {
                    let angle = 2.0 * std::f64::consts::PI * m as f64 / n as f64;
                    (angle.cos(), angle.sin())
                })
                .unzip();
            Self { n, cos, sin }
        }
    }

    impl RealFft for NaiveFft {
        fn forward(&mut self, input: &[f32], output: &mut [f32]) {
            let n = self.n;
            assert_eq!(input.len(), n);
            assert_eq!(output.len(), n);
            for k in 0..=n / 2 {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (t, &x) in input.iter().enumerate() {
                    let idx = (k * t) % n;
                    re += x as f64 * self.cos[idx];
                    im -= x as f64 * self.sin[idx];
                }
                if k == 0 {
                    output[0] = re as f32;
                } else if k == n / 2 {
                    output[n - 1] = re as f32;
                } else {
                    output[2 * k - 1] = re as f32;
                    output[2 * k] = im as f32;
                }
            }
        }

        fn backward(&mut self, input: &[f32], output: &mut [f32]) {
            let n = self.n;
            assert_eq!(input.len(), n);
            assert_eq!(output.len(), n);
            for (t, out) in output.iter_mut().enumerate() {
                let mut sum = input[0] as f64;
                for k in 1..n / 2 {
                    let a = input[2 * k - 1] as f64;
                    let b = input[2 * k] as f64;
                    let idx = (k * t) % n;
                    // 2 Re((a + ib)(cos + i sin)) = 2 (a cos - b sin)
                    sum += 2.0 * (a * self.cos[idx] - b * self.sin[idx]);
                }
                let nyquist = input[n - 1] as f64;
                sum += if t % 2 == 0 { nyquist } else { -nyquist };
                *out = sum as f32;
            }
        }
    }

    struct NaiveFftFactory;

    impl RealFftFactory for NaiveFftFactory {
        fn create(&self, fft_size: usize) -> Box<dyn RealFft> {
            Box::new(NaiveFft::new(fft_size))
        }
    }

    /// A fake inner component. It copies its input to its output, and returns
    /// the next of `results`, or `Some(0.0)` once they run out.
    struct FakeInner {
        frame_size: usize,
        frames_per_second: usize,
        delay: TimeDelta,
        results: VecDeque<Option<f64>>,
        clears: Rc<Cell<usize>>,
    }

    impl VoiceIsolationComponent for FakeInner {
        fn process_audio(&mut self, input: &[f32], output: &mut [f32]) -> Option<f64> {
            output.copy_from_slice(input);
            self.results.pop_front().unwrap_or(Some(0.0))
        }

        fn frame_size(&self) -> usize {
            self.frame_size
        }

        fn frames_per_second(&self) -> usize {
            self.frames_per_second
        }

        fn clear_buffers(&mut self) {
            self.clears.set(self.clears.get() + 1);
        }

        fn algorithmic_delay(&self) -> TimeDelta {
            self.delay
        }
    }

    fn fake_inner(frame_size: usize, frames_per_second: usize, delay: TimeDelta) -> FakeInner {
        FakeInner {
            frame_size,
            frames_per_second,
            delay,
            results: VecDeque::new(),
            clears: Rc::new(Cell::new(0)),
        }
    }

    fn stft_with(inner: FakeInner) -> StftVoiceIsolation {
        StftVoiceIsolation::new(Box::new(inner), &NaiveFftFactory)
    }

    /// The gtest rule of `EXPECT_FLOAT_EQ`: the values are at most 4 units in
    /// the last place apart.
    fn float_almost_equal(actual: f32, expected: f32) -> bool {
        if actual.is_nan() || expected.is_nan() {
            return false;
        }
        let ordered = |x: f32| -> i64 {
            let bits = x.to_bits() as i64;
            if bits & 0x8000_0000 != 0 {
                -(bits & 0x7fff_ffff)
            } else {
                bits
            }
        };
        (ordered(actual) - ordered(expected)).abs() <= 4
    }

    #[test]
    fn voice_isolation_windowed_fft_window_ola_property() {
        const FFT_SIZE: usize = 480;
        const NUM_HOPS_PER_BLOCK: usize = 2;
        let windowed_fft = WindowedFft::new(FFT_SIZE, &NaiveFftFactory);

        let window = windowed_fft.fft_window_for_testing();
        let inv_window = windowed_fft.inv_fft_window_for_testing();

        assert_eq!(window.len(), FFT_SIZE);
        assert_eq!(window.len(), inv_window.len());

        let half_size = FFT_SIZE / NUM_HOPS_PER_BLOCK;

        // Periodic Hann window boundary values: w[0] == 0 and w[N/2] == 1,
        // while w[N-1] == w[1] > 0.
        assert_eq!(window[0], 0.0f32);
        assert_eq!(window[half_size], 1.0f32);
        assert!(window[FFT_SIZE - 1] > 0.0f32);
        for i in 1..half_size {
            assert_eq!(window[i], window[FFT_SIZE - i], "Asymmetry at index {i}");
        }

        // The COLA property (w[i] + w[i + N/2] = 1.0) and the WOLA property
        // (w[i] * inv_w[i] + w[i + N/2] * inv_w[i + N/2] = 1.0).
        for i in 0..half_size {
            let sum = window[i] + window[i + half_size];
            assert!(float_almost_equal(sum, 1.0f32), "index={i}: {sum}");
            let val1 = window[i] * inv_window[i];
            let val2 = window[i + half_size] * inv_window[i + half_size];
            let total = val1 + val2;
            assert!(float_almost_equal(total, 1.0f32), "index={i}: {total}");
        }
    }

    #[test]
    fn voice_isolation_windowed_fft_identity_transform_reconstructs_signal_with_algorithmic_delay()
    {
        const FFT_SIZE: usize = 480;
        const HOP_SIZE: usize = FFT_SIZE / 2;
        let mut windowed_fft = WindowedFft::new(FFT_SIZE, &NaiveFftFactory);

        let input_signal: Vec<f32> = (0..FFT_SIZE * 4)
            .map(|i| 0.5f32 * (i as f32 * 0.03f32).sin() + 0.25f32 * (i as f32 * 0.11f32).cos())
            .collect();
        let mut output_signal = vec![0.0f32; FFT_SIZE * 4];
        let mut dft_buffer = vec![0.0f32; FFT_SIZE * 2];

        for i in (0..=input_signal.len() - FFT_SIZE).step_by(FFT_SIZE) {
            windowed_fft.forward_transform(&input_signal[i..i + FFT_SIZE], &mut dft_buffer);
            windowed_fft.inverse_transform(&dft_buffer, &mut output_signal[i..i + FFT_SIZE]);
        }

        // The output matches the input, delayed by the algorithmic latency.
        for i in HOP_SIZE..output_signal.len() {
            let diff = (output_signal[i] - input_signal[i - HOP_SIZE]).abs();
            assert!(diff <= 1e-5f32, "Mismatch at index {i}: {diff}");
        }
    }

    #[test]
    fn stft_voice_isolation_creation() {
        let _stft = stft_with(fake_inner(320, 50, TimeDelta::ZERO));
    }

    #[test]
    fn stft_voice_isolation_frame_size_and_delay() {
        // The inner component works on two FFTs per step (640 floats), so the
        // outer frame is 320 samples at 50 frames per second.
        const FFT_SIZE: usize = 2 * 2 * 160;
        const FRAME_SIZE: usize = 2 * 160;
        const FRAMES_PER_SECOND: usize = 50;

        // The inner component adds 5 ms of delay.
        let stft = stft_with(fake_inner(
            FFT_SIZE,
            FRAMES_PER_SECOND,
            TimeDelta::from_millis(5),
        ));
        assert_eq!(stft.frame_size(), FRAME_SIZE);
        assert_eq!(stft.frames_per_second(), FRAMES_PER_SECOND);

        // The STFT adds half an FFT window (one hop): 0.5 / 50 = 10 ms.
        // The total is 5 ms + 10 ms = 15 ms.
        assert_eq!(stft.algorithmic_delay(), TimeDelta::from_millis(15));
    }

    #[test]
    fn stft_voice_isolation_process_audio_loopback() {
        // Near perfect reconstruction with a passthrough inner component.
        const FFT_SIZE: usize = 2 * 2 * 160;
        let mut stft = stft_with(fake_inner(2 * FFT_SIZE, 50, TimeDelta::ZERO));
        assert_eq!(stft.frame_size(), FFT_SIZE);

        let frame_size = stft.frame_size();
        let mut input = vec![0.0f32; frame_size];
        let mut output = vec![0.0f32; frame_size];

        // The STFT delays the signal by one hop, which is half a frame.
        const NUM_FRAMES: usize = 10;
        let mut full_input: Vec<f32> = Vec::new();
        let mut full_output: Vec<f32> = Vec::new();

        for i in 0..NUM_FRAMES {
            for (j, value) in input.iter_mut().enumerate() {
                *value = ((i * frame_size + j) as f32 * 0.01f32).sin()
                    + ((42 + i * frame_size + j) as f32 * 0.1f32).sin();
                full_input.push(*value);
            }
            stft.process_audio(&input, &mut output);
            full_output.extend_from_slice(&output);
        }

        // Compare input and output accounting for the delay of half a frame.
        let delay = frame_size / 2;
        for i in delay..full_output.len() - delay {
            let diff = (full_output[i] - full_input[i - delay]).abs();
            assert!(diff <= 1e-6f32, "Frame {i}: {diff}");
        }
    }

    #[test]
    fn stft_voice_isolation_clear_buffers_resets_history_and_forwards() {
        const FFT_SIZE: usize = 320;
        let inner = fake_inner(2 * FFT_SIZE, 50, TimeDelta::ZERO);
        let clears = Rc::clone(&inner.clears);
        let mut stft = stft_with(inner);
        let frame_size = stft.frame_size();
        let ones = vec![1.0f32; frame_size];
        let zeros = vec![0.0f32; frame_size];
        let mut output = vec![0.0f32; frame_size];

        stft.process_audio(&ones, &mut output);

        // The processing of the input gives output that is not zero, so that
        // the effect of clear_buffers below is visible.
        assert!(output.iter().any(|&v| v != 0.0f32));

        // Clearing the buffers forwards the call once, and discards the
        // history, so a frame of silence after it gives silence.
        assert_eq!(clears.get(), 0);
        stft.clear_buffers();
        assert_eq!(clears.get(), 1);

        stft.process_audio(&zeros, &mut output);
        for &value in &output {
            assert!(float_almost_equal(value, 0.0f32), "{value}");
        }
    }

    #[test]
    fn stft_voice_isolation_forwards_noise_power_from_internal_component() {
        const FFT_SIZE: usize = 160;
        const FRAMES_PER_SECOND: usize = 50;
        const EXPECTED_NOISE_POWER: f64 = 0.25;

        let mut inner = fake_inner(2 * FFT_SIZE, FRAMES_PER_SECOND, TimeDelta::ZERO);
        inner.results = VecDeque::from([Some(EXPECTED_NOISE_POWER), None]);
        let mut stft = stft_with(inner);
        let input = vec![0.0f32; stft.frame_size()];
        let mut output = vec![0.0f32; stft.frame_size()];

        assert_eq!(
            stft.process_audio(&input, &mut output),
            Some(EXPECTED_NOISE_POWER)
        );
        assert_eq!(stft.process_audio(&input, &mut output), None);
    }
}
