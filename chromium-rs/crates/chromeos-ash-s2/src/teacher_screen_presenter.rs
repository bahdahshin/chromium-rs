// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/teacher_screen_presenter.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;

/// `ash::boca::TeacherScreenPresenter`.
pub trait TeacherScreenPresenter {
    /// Starts presenting the teacher's screen to the receiver. `success_cb` is
    /// called with whether it worked, and `disconnected_cb` when the connection is
    /// lost.
    fn start(
        &mut self,
        receiver_id: &str,
        receiver_name: &str,
        teacher_identity: UserIdentity,
        is_session_active: bool,
        success_cb: Box<dyn FnOnce(bool)>,
        disconnected_cb: Box<dyn FnOnce()>,
    );

    /// Stops presenting. `success_cb` is called with whether it worked.
    fn stop(&mut self, success_cb: Box<dyn FnOnce(bool)>);

    /// Whether the screen is presented.
    fn is_presenting(&mut self) -> bool;
}
