// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/student_screen_presenter.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;

/// `ash::boca::StudentScreenPresenter`.
pub trait StudentScreenPresenter {
    /// Starts presenting the screen to the receiver. `success_cb` is called with
    /// whether it worked, and `disconnected_cb` when the connection is lost.
    fn start(
        &mut self,
        receiver_id: &str,
        student_identity: &UserIdentity,
        student_device_id: &str,
        success_cb: Box<dyn FnOnce(bool)>,
        disconnected_cb: Box<dyn FnOnce()>,
    );

    /// Checks the connection.
    fn check_connection(&mut self);

    /// Stops presenting. `success_cb` is called with whether it worked.
    fn stop(&mut self, success_cb: Box<dyn FnOnce(bool)>);

    /// Whether the screen is presented. With `student_id`, whether it is presented
    /// for that student.
    fn is_presenting(&mut self, student_id: Option<&str>) -> bool;
}
