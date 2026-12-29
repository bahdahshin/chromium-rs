// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/babel_orca_controller.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

/// `ash::babelorca::BabelOrcaController`.
pub trait BabelOrcaController {
    /// Called when a session starts.
    fn on_session_started(&mut self);

    /// Called when a session ends.
    fn on_session_ended(&mut self);

    /// Called when the caption configuration of the session changes.
    fn on_session_caption_config_updated(
        &mut self,
        session_captions_enabled: bool,
        translations_enabled: bool,
    );

    /// Called when the local caption configuration changes.
    fn on_local_caption_config_updated(&mut self, local_captions_enabled: bool);

    /// Whether this device is the producer of the captions.
    fn is_producer(&mut self) -> bool;
}
