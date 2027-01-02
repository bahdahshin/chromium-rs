// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/projector/projector_client.h` and `.cc`: the client that the
//! Projector app uses in the browser.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use ash_public_s3::projector_controller::NewScreencastPrecondition;
use ash_public_s3::speech_recognition_availability::SpeechRecognitionAvailability;

use crate::singleton::{self, Registration};

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn ProjectorClient>>> = const { RefCell::new(None) };
}

/// `ash::ProjectorClient`.
pub trait ProjectorClient {
    fn get_speech_recognition_availability(&self) -> SpeechRecognitionAvailability;

    fn start_speech_recognition(&self);

    fn stop_speech_recognition(&self);

    fn force_end_speech_recognition(&self);

    /// The base storage path, normally the DriveFS mounted folder, or the
    /// download folder when the extended feature flag is off. `None` if the base
    /// path is not available.
    fn get_base_storage_path(&self) -> Option<PathBuf>;

    fn is_drive_fs_mounted(&self) -> bool;

    /// Whether the Drive mount failed. Drive does not retry automatically.
    fn is_drive_fs_mount_failed(&self) -> bool;

    /// Opens the Projector SWA, which shows the Projector Gallery view.
    fn open_projector_app(&self);

    /// Minimizes the Projector SWA.
    fn minimize_projector_app(&self);

    /// Tells the Projector SWA whether it can start a new Projector session.
    fn on_new_screencast_precondition_changed(&self, precondition: &NewScreencastPrecondition);

    /// Suppresses or resumes the system notification for `screencast_paths`.
    fn toggle_file_syncing_notification_for_paths(
        &self,
        screencast_paths: &[PathBuf],
        suppress: bool,
    );
}

impl dyn ProjectorClient {
    /// `ProjectorClient::Get()`.
    pub fn get() -> Option<Rc<dyn ProjectorClient>> {
        singleton::current(&INSTANCE)
    }
}

/// Registers `client` as the singleton of this thread.
///
/// # Panics
///
/// Panics if another client of this thread is still registered.
pub fn register(client: &Rc<dyn ProjectorClient>) -> Registration<dyn ProjectorClient> {
    singleton::register(&INSTANCE, client)
}
