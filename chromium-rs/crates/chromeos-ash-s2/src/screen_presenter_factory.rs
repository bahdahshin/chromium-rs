// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/screen_presenter_factory.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;

use crate::student_screen_presenter::StudentScreenPresenter;
use crate::teacher_screen_presenter::TeacherScreenPresenter;

/// `ash::boca::ScreenPresenterFactory`.
pub trait ScreenPresenterFactory {
    /// Creates a student screen presenter. `None` where the C++ returns a null
    /// `unique_ptr`.
    fn create_student_screen_presenter(
        &mut self,
        session_id: &str,
        teacher_identity: &UserIdentity,
        teacher_device_id: &str,
    ) -> Option<Box<dyn StudentScreenPresenter>>;

    /// Creates a teacher screen presenter. `None` where the C++ returns a null
    /// `unique_ptr`.
    fn create_teacher_screen_presenter(
        &mut self,
        teacher_device_id: &str,
    ) -> Option<Box<dyn TeacherScreenPresenter>>;
}
