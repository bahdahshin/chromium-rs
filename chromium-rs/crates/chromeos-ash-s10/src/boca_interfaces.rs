// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the interface headers of the Boca feature:
//! `chromeos/ash/components/boca/babelorca/transcript_sender.h`,
//! `chromeos/ash/components/boca/shared_crd_session_wrapper.h` and
//! `chromeos/ash/components/boca/spotlight/spotlight_oauth_token_fetcher.h`. Each is a
//! pure virtual class, so each is a trait. The implementations are in other slices.
//!
//! `media::SpeechRecognitionResult` is in no crate of this port, so it is the type
//! parameter `R` of [`TranscriptSender`].

/// `ash::babelorca::TranscriptSender`.
pub trait TranscriptSender<R: ?Sized> {
    /// Sends a transcription result in `language`.
    fn send_transcription_update(&self, transcript: &R, language: &str);
}

/// `ash::boca::SharedCrdSessionWrapper`.
pub trait SharedCrdSessionWrapper {
    /// Starts the CRD host for `receiver_email`. `success_callback` gets the access
    /// code, `error_callback` runs on an error, and `session_finished_callback` runs
    /// when the session ends.
    fn start_crd_host(
        &self,
        receiver_email: &str,
        success_callback: Box<dyn FnOnce(&str)>,
        error_callback: Box<dyn FnOnce()>,
        session_finished_callback: Box<dyn FnOnce()>,
    );

    /// Ends the session.
    fn terminate_session(&self);
}

/// `ash::boca::SpotlightOAuthTokenFetcher`.
pub trait SpotlightOAuthTokenFetcher {
    /// Starts the fetch. `done_callback` gets the token, or `None` if it failed.
    fn start(&self, done_callback: Box<dyn FnOnce(Option<String>)>);

    /// The robot email of the device.
    fn get_device_robot_email(&self) -> String;
}
