// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/curtain/security_curtain_controller.{h,cc}`: the interface and
//! [`InitParams`].
//!
//! `views::View` has no crate, so the view that the factory makes is the
//! associated type `View` of [`SecurityCurtainController`].

use std::rc::Rc;

use chromium_base::time::TimeDelta;

/// `ash::curtain::ViewFactory`: `RepeatingCallback<unique_ptr<views::View>()>`.
/// It is called once for each monitor. The C++ default is a null callback.
pub type ViewFactory<V> = Rc<dyn Fn() -> V>;

/// `SecurityCurtainController::InitParams`: the options of `Enable()`.
pub struct InitParams<V> {
    /// Factory that creates the view shown as the curtain overlay.
    pub curtain_factory: Option<ViewFactory<V>>,
    /// The delay until muting audio output. `TimeDelta()` mutes immediately,
    /// `TimeDelta::Max()` never mutes, any other value is a delay.
    pub mute_audio_output_after: TimeDelta,
    pub mute_audio_input: bool,
    pub disable_camera_access: bool,
    /// Disables all input devices (mouse, keyboard, touch, ...) while the
    /// security curtain is showing.
    pub disable_input_devices: bool,
}

impl<V> Default for InitParams<V> {
    /// `InitParams()`: the booleans are true, and the delay is zero.
    fn default() -> Self {
        Self {
            curtain_factory: None,
            mute_audio_output_after: TimeDelta::default(),
            mute_audio_input: true,
            disable_camera_access: true,
            disable_input_devices: true,
        }
    }
}

impl<V> InitParams<V> {
    /// `InitParams(curtain_factory)`.
    pub fn with_curtain_factory(curtain_factory: ViewFactory<V>) -> Self {
        Self {
            curtain_factory: Some(curtain_factory),
            ..Self::default()
        }
    }
}

/// `ash::curtain::SecurityCurtainController`.
pub trait SecurityCurtainController {
    /// The `views::View` that the curtain factory makes.
    type View;

    /// `Enable`: shows a curtain overlay over all displays and blocks all local
    /// user input.
    fn enable(&mut self, params: InitParams<Self::View>);

    /// `Disable`: disables the security curtain.
    fn disable(&mut self);

    /// `IsEnabled`: whether the security curtain is currently enabled.
    fn is_enabled(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_params_block_input_and_mute_now() {
        let params: InitParams<u8> = InitParams::default();
        assert!(params.curtain_factory.is_none());
        assert_eq!(TimeDelta::default(), params.mute_audio_output_after);
        assert!(params.mute_audio_input);
        assert!(params.disable_camera_access);
        assert!(params.disable_input_devices);
    }

    #[test]
    fn factory_is_kept_and_can_be_called_for_each_monitor() {
        let params = InitParams::with_curtain_factory(Rc::new(|| 5_u8));
        let factory = params.curtain_factory.clone();
        let Some(factory) = factory else {
            panic!("the factory is set");
        };
        assert_eq!(5, factory());
        assert_eq!(5, factory());
        assert!(params.mute_audio_input);
    }
}
