// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/ttc/app/public/conversation.h`.
//!
//! `ttc::Conversation` is an interface. The page context update, the audio
//! parameters and the session journal are other classes, so they are
//! associated types.

/// `ttc::Conversation::HotlAudioSinkCallback` and `AudioCaptureTapCallback`:
/// a repeating callback that gets the PCM samples and their parameters.
pub type AudioCallback<P> = Box<dyn FnMut(&[i16], &P)>;

/// `ttc::Conversation`.
pub trait Conversation {
    /// `ttc::PageContextUpdate`.
    type PageContextUpdate;
    /// `media::AudioParameters`.
    type AudioParameters: ?Sized;
    /// `ttc::SessionJournal`.
    type SessionJournal: ?Sized;

    /// `Start()`.
    fn start(&mut self);

    /// `Stop()`.
    fn stop(&mut self);

    /// `SendTextInput(const std::string& text)`.
    fn send_text_input(&mut self, text: &str);

    /// `SendContextUpdate(PageContextUpdate update)`.
    fn send_context_update(&mut self, update: Self::PageContextUpdate);

    /// `OnPageContextInvalidated()`.
    fn on_page_context_invalidated(&mut self);

    /// `SetMicMuted(bool muted)`.
    fn set_mic_muted(&mut self, muted: bool);

    /// `SetHotlAudioSink(HotlAudioSinkCallback sink)`: called with the PCM
    /// samples and their parameters.
    fn set_hotl_audio_sink(&mut self, sink: AudioCallback<Self::AudioParameters>);

    /// `SetAudioCaptureTap(AudioCaptureTapCallback tap)`: called with the PCM
    /// samples and their parameters.
    fn set_audio_capture_tap(&mut self, tap: AudioCallback<Self::AudioParameters>);

    /// `GetJournal()`.
    fn get_journal(&mut self) -> &mut Self::SessionJournal;
}
