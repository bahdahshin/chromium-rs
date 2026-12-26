// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/backend_session.h`.
//!
//! The mojo pending remotes and bad-message callbacks of the C++ interface are
//! the mojom traits and boxed closures of the Rust one.

use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    AppendOptions, AsrStreamOptions, AsrStreamResponder, AudioData, ContextClient, GenerateOptions,
    HintOptions, Input, StreamingResponder,
};

/// The callback of `score_tokens`: one probability per text, or `None`.
pub type ScoreTokensCallback = Box<dyn FnOnce(Option<&[f32]>)>;

/// The callback of `get_probabilities_blocking`.
pub type ProbabilitiesCallback = Box<dyn FnOnce(&[f32])>;

/// `BackendSession`: one session of a loaded model. Calls that take a callback
/// run it when the operation completes.
pub trait BackendSession {
    /// Appends input to a session. Calls `on_complete` when the append has
    /// completed. `bad_message_callback` reports a malformed request.
    fn append(
        &mut self,
        options: AppendOptions,
        client: Box<dyn ContextClient>,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        on_complete: Box<dyn FnOnce()>,
    );

    /// Generates output for this session. Calls `on_complete` when all output
    /// has completed.
    fn generate(
        &mut self,
        input: GenerateOptions,
        response: Box<dyn StreamingResponder>,
        on_complete: Box<dyn FnOnce()>,
    );

    /// Calls `callback` with the size of `input` in tokens.
    fn size_in_tokens(
        &mut self,
        input: Input,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        callback: Box<dyn FnOnce(u32)>,
    );

    /// Gets the probability score of the first token in `text` on top of the
    /// current context.
    fn score(&mut self, text: &str, callback: Box<dyn FnOnce(f32)>);

    /// Gets the probability score of the first token in each entry of `texts`
    /// on top of the current context, without modifying this session's
    /// context. `texts` must be non-empty. The callback gets one probability
    /// per entry in the same order, or `None` on failure.
    fn score_tokens(&mut self, texts: Vec<String>, callback: ScoreTokensCallback);

    /// Gets the probability for a series of tokens on top of the current
    /// context.
    fn get_probabilities_blocking(&mut self, input: &str, callback: ProbabilitiesCallback);

    /// Clones the current session. The clone has the same context as this one.
    fn clone_session(&mut self) -> Box<dyn BackendSession>;

    /// Starts a new Automatic Speech Recognition transcription stream.
    fn asr_stream(&mut self, options: AsrStreamOptions, responder: Box<dyn AsrStreamResponder>);

    /// Adds a chunk of audio to the ASR stream.
    fn asr_add_audio_chunk(&mut self, data: AudioData);

    /// Ends the current ASR stream, flushing remaining audio and sending the
    /// final results followed by `on_complete` to the responder.
    fn asr_end_stream(&mut self);

    /// Provides hints about future requests.
    fn hint(&mut self, options: HintOptions);
}
