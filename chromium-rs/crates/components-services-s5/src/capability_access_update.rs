// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/capability_access_update.{h,cc}`.

use std::fmt;

use components_services_s4::capability_access::CapabilityAccess;
use components_user_manager_s1::account_id::AccountId;

/// `apps::CapabilityAccessUpdate`: a view of the state and the delta of one
/// capability access notification. Both are borrowed, as the C++ pointers are.
#[derive(Clone, Copy)]
pub struct CapabilityAccessUpdate<'a> {
    state: Option<&'a CapabilityAccess>,
    delta: Option<&'a CapabilityAccess>,
    account_id: &'a AccountId,
}

impl<'a> CapabilityAccessUpdate<'a> {
    /// `CapabilityAccessUpdate::Merge`: copies the known fields of `delta` into
    /// `state`. Nothing happens when `delta` is `None`. The app IDs must match:
    /// a mismatch is a DCHECK failure and leaves `state` unchanged.
    pub fn merge(state: &mut CapabilityAccess, delta: Option<&CapabilityAccess>) {
        let Some(delta) = delta else {
            return;
        };
        if delta.app_id != state.app_id {
            debug_assert!(
                false,
                "inconsistent (app_id): ({}) vs ({})",
                delta.app_id, state.app_id
            );
            return;
        }
        components_services_s2::set_optional_value!(delta, state, camera);
        components_services_s2::set_optional_value!(delta, state, microphone);
        // When adding new fields to the CapabilityAccess Mojo type, this function
        // should also be updated.
    }

    /// `CapabilityAccessUpdate(state, delta, account_id)`. At least one of
    /// `state` and `delta` must be set (DCHECK). When both are set, their app
    /// IDs must match (DCHECK).
    pub fn new(
        state: Option<&'a CapabilityAccess>,
        delta: Option<&'a CapabilityAccess>,
        account_id: &'a AccountId,
    ) -> Self {
        debug_assert!(state.is_some() || delta.is_some());
        if let (Some(state), Some(delta)) = (state, delta) {
            debug_assert!(state.app_id == delta.app_id);
        }
        Self {
            state,
            delta,
            account_id,
        }
    }

    /// `StateIsNull`: whether this is the first update for the app ID.
    pub fn state_is_null(&self) -> bool {
        self.state.is_none()
    }

    /// `AppId`. The constructor requires that `state` or `delta` is set.
    pub fn app_id(&self) -> &str {
        match (self.delta, self.state) {
            (Some(delta), _) => &delta.app_id,
            (None, Some(state)) => &state.app_id,
            (None, None) => "",
        }
    }

    /// `Camera`: the delta's value when set, else the state's, else unset.
    pub fn camera(&self) -> Option<bool> {
        self.delta
            .and_then(|delta| delta.camera)
            .or_else(|| self.state.and_then(|state| state.camera))
    }

    /// `CameraChanged`: the delta sets the camera and the state does not have
    /// the same value.
    pub fn camera_changed(&self) -> bool {
        self.delta.is_some_and(|delta| {
            delta.camera.is_some()
                && match self.state {
                    None => true,
                    Some(state) => delta.camera != state.camera,
                }
        })
    }

    /// `Microphone`: the delta's value when set, else the state's, else unset.
    pub fn microphone(&self) -> Option<bool> {
        self.delta
            .and_then(|delta| delta.microphone)
            .or_else(|| self.state.and_then(|state| state.microphone))
    }

    /// `MicrophoneChanged`: the delta sets the microphone and the state does not
    /// have the same value.
    pub fn microphone_changed(&self) -> bool {
        self.delta.is_some_and(|delta| {
            delta.microphone.is_some()
                && match self.state {
                    None => true,
                    Some(state) => delta.microphone != state.microphone,
                }
        })
    }

    /// `AccountId`.
    pub fn account_id(&self) -> &AccountId {
        self.account_id
    }

    /// `IsAccessingAnyCapability`: the camera or the microphone is on.
    pub fn is_accessing_any_capability(&self) -> bool {
        self.camera().unwrap_or(false) || self.microphone().unwrap_or(false)
    }
}

/// `operator<<` of `CapabilityAccessUpdate`. `std::endl` is a newline.
impl fmt::Display for CapabilityAccessUpdate<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "AppId: {}", self.app_id())?;
        writeln!(
            f,
            "Camera: {}",
            components_services_s2::print_optional_bool!(self.camera())
        )?;
        writeln!(
            f,
            "Microphone: {}",
            components_services_s2::print_optional_bool!(self.microphone())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_ID: &str = "abcdefgh";

    /// The values that the C++ fixture expects.
    #[derive(Default)]
    struct Expect {
        camera: Option<bool>,
        camera_changed: bool,
        microphone: Option<bool>,
        microphone_changed: bool,
    }

    fn check(
        state: Option<&CapabilityAccess>,
        delta: Option<&CapabilityAccess>,
        account_id: &AccountId,
        expect: &Expect,
    ) {
        let update = CapabilityAccessUpdate::new(state, delta, account_id);
        assert_eq!(APP_ID, update.app_id());
        assert_eq!(state.is_none(), update.state_is_null());
        assert_eq!(expect.camera, update.camera());
        assert_eq!(expect.camera_changed, update.camera_changed());
        assert_eq!(expect.microphone, update.microphone());
        assert_eq!(expect.microphone_changed, update.microphone_changed());
        assert_eq!(*account_id, *update.account_id());
    }

    /// The C++ fixture keeps pointers to the state and the delta, so it sees
    /// their later changes. Here a new view is made after each change.
    fn run_test(mut state: Option<CapabilityAccess>, mut delta: Option<CapabilityAccess>) {
        let account_id = AccountId::from_user_email("test@gmail.com");
        let mut expect = Expect::default();
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);

        // Camera.
        if let Some(s) = state.as_mut() {
            s.camera = Some(false);
            expect.camera = Some(false);
            expect.camera_changed = false;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);
        if let Some(d) = delta.as_mut() {
            d.camera = Some(true);
            expect.camera = Some(true);
            expect.camera_changed = true;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);
        if let Some(s) = state.as_mut() {
            CapabilityAccessUpdate::merge(s, delta.as_ref());
            expect.camera_changed = false;
            expect.microphone_changed = false;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);

        // Microphone.
        if let Some(s) = state.as_mut() {
            s.microphone = Some(false);
            expect.microphone = Some(false);
            expect.microphone_changed = false;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);
        if let Some(d) = delta.as_mut() {
            d.microphone = Some(true);
            expect.microphone = Some(true);
            expect.microphone_changed = true;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);
        if let Some(s) = state.as_mut() {
            CapabilityAccessUpdate::merge(s, delta.as_ref());
            expect.camera_changed = false;
            expect.microphone_changed = false;
        }
        check(state.as_ref(), delta.as_ref(), &account_id, &expect);
    }

    #[test]
    fn state_is_non_null() {
        run_test(Some(CapabilityAccess::new(APP_ID)), None);
    }

    #[test]
    fn delta_is_non_null() {
        run_test(None, Some(CapabilityAccess::new(APP_ID)));
    }

    #[test]
    fn both_are_non_null() {
        run_test(
            Some(CapabilityAccess::new(APP_ID)),
            Some(CapabilityAccess::new(APP_ID)),
        );
    }

    #[test]
    fn is_accessing_any_capability_empty() {
        let state = CapabilityAccess::new(APP_ID);
        let account_id = AccountId::from_user_email("test@gmail.com");
        let update = CapabilityAccessUpdate::new(Some(&state), None, &account_id);
        assert!(!update.is_accessing_any_capability());
    }

    #[test]
    fn is_accessing_any_capability_state_accessing_microphone() {
        let mut state = CapabilityAccess::new(APP_ID);
        state.microphone = Some(true);
        let account_id = AccountId::from_user_email("test@gmail.com");
        let update = CapabilityAccessUpdate::new(Some(&state), None, &account_id);
        assert!(update.is_accessing_any_capability());
    }

    #[test]
    fn is_accessing_any_capability_state_accessing_camera() {
        let mut state = CapabilityAccess::new(APP_ID);
        state.camera = Some(true);
        let account_id = AccountId::from_user_email("test@gmail.com");
        let update = CapabilityAccessUpdate::new(Some(&state), None, &account_id);
        assert!(update.is_accessing_any_capability());
    }

    #[test]
    fn is_accessing_any_capability_delta_no_microphone() {
        let mut state = CapabilityAccess::new(APP_ID);
        state.microphone = Some(true);
        let mut delta = CapabilityAccess::new(APP_ID);
        delta.microphone = Some(false);
        let account_id = AccountId::from_user_email("test@gmail.com");
        let update = CapabilityAccessUpdate::new(Some(&state), Some(&delta), &account_id);
        assert!(!update.is_accessing_any_capability());
    }

    #[test]
    fn merge_with_inconsistent_app_id_is_ignored_in_release() {
        let mut state = CapabilityAccess::new("one");
        let mut delta = CapabilityAccess::new("two");
        delta.camera = Some(true);
        if cfg!(debug_assertions) {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                CapabilityAccessUpdate::merge(&mut state, Some(&delta));
            }));
            assert!(result.is_err());
        } else {
            CapabilityAccessUpdate::merge(&mut state, Some(&delta));
            assert_eq!(state.camera, None);
        }
    }
}
