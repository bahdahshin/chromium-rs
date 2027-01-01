// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/user_education/user_education_delegate.h`: the delegate of the user
//! education tutorials.
//!
//! The identifiers, the tutorial types, the launch source and the element
//! context are defined outside this slice, so they are associated types.

use components_user_manager_s1::account_id::AccountId;

/// `ash::UserEducationDelegate`.
pub trait UserEducationDelegate {
    /// `ui::ElementIdentifier`.
    type ElementIdentifier;
    /// `ash::TutorialId`.
    type TutorialId: Copy + Eq;
    /// `ash::SystemWebAppType`.
    type SystemWebAppType;
    /// `apps::LaunchSource`.
    type LaunchSource;
    /// `user_education::TutorialDescription`.
    type TutorialDescription;
    /// `ui::ElementContext`.
    type ElementContext;

    /// The identifier for an element of `app_id`, if one exists.
    fn get_element_identifier_for_app_id(&self, app_id: &str) -> Option<Self::ElementIdentifier>;

    /// Whether the user of `account_id` is new. `None` until the first app list
    /// sync of the session is completed. The C++ returns a reference; this
    /// returns a copy.
    fn is_new_user(&self, account_id: &AccountId) -> Option<bool>;

    /// Whether the tutorial `tutorial_id` is registered for the user.
    fn is_tutorial_registered(&self, account_id: &AccountId, tutorial_id: Self::TutorialId)
        -> bool;

    /// Registers the tutorial `tutorial_id` for the user.
    fn register_tutorial(
        &self,
        account_id: &AccountId,
        tutorial_id: Self::TutorialId,
        tutorial_description: Self::TutorialDescription,
    );

    /// Starts the registered tutorial `tutorial_id`. Any running tutorial is
    /// cancelled. One of the two callbacks runs when the tutorial finishes.
    fn start_tutorial(
        &self,
        account_id: &AccountId,
        tutorial_id: Self::TutorialId,
        element_context: Self::ElementContext,
        completed_callback: Box<dyn FnOnce()>,
        aborted_callback: Box<dyn FnOnce()>,
    );

    /// Aborts the running tutorial. If `tutorial_id` is given, only if it matches.
    fn abort_tutorial(&self, account_id: &AccountId, tutorial_id: Option<Self::TutorialId>);

    /// Launches the system web app of `system_web_app_type` asynchronously on
    /// the display `display_id`.
    fn launch_system_web_app_async(
        &self,
        account_id: &AccountId,
        system_web_app_type: Self::SystemWebAppType,
        launch_source: Self::LaunchSource,
        display_id: i64,
    );

    /// Whether a tutorial is running. If `tutorial_id` is given, whether that
    /// tutorial is running.
    fn is_running_tutorial(
        &self,
        account_id: &AccountId,
        tutorial_id: Option<Self::TutorialId>,
    ) -> bool;
}
