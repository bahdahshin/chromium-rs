// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/gamepad/public/cpp/gamepad_mojom_traits.h` and `.cc`.
//!
//! The C++ specializes `mojo::StructTraits` and `mojo::EnumTraits`. The
//! mojom types of `device/gamepad/public/mojom/gamepad.mojom` are generated
//! code that no crate has. The [`mojom`] module holds the enums and the
//! data-view traits that the generated code provides. The serializer and the
//! deserializer of mojo implement those traits. The functions here are the
//! traits' own logic: the `Read` functions and the conversions between the
//! enums. The `StructTraits` and `EnumTraits` specializations become unit
//! structs with associated functions.
//!
//! A nested struct that the C++ reads with `data.ReadOrientation(&out)` is a
//! `read_*` method in the view trait, which fills `out` and returns false when
//! the message is rejected. The deserializer calls this module's `read` for the
//! nested struct, or `set_to_null` when the wire value is null.

use chromeos_ash_s37::gamepad::{
    Gamepad, GamepadButton, GamepadButtonType, GamepadHand, GamepadHapticActuator,
    GamepadHapticActuatorType, GamepadMapping, GamepadPose, GamepadQuaternion, GamepadTouch,
    GamepadVector, BUTTONS_LENGTH_CAP, ID_LENGTH_CAP, TOUCH_EVENTS_LENGTH_CAP,
};

/// The types of `device/gamepad/public/mojom/gamepad.mojom`, and the data
/// views of its structs, which the generated code provides.
pub mod mojom {
    use chromeos_ash_s37::gamepad::{
        GamepadButton, GamepadHapticActuator, GamepadPose, GamepadQuaternion, GamepadTouch,
        GamepadVector,
    };

    /// `mojom::GamepadButtonType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum GamepadButtonType {
        GamepadButtonTypeNonStandard,
        GamepadButtonTypeStandard,
        GamepadButtonTypeTrackpad,
    }

    /// `mojom::GamepadHapticActuatorType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum GamepadHapticActuatorType {
        GamepadHapticActuatorTypeVibration,
        GamepadHapticActuatorTypeDualRumble,
        GamepadHapticActuatorTypeTriggerRumble,
    }

    /// `mojom::GamepadMapping`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum GamepadMapping {
        GamepadMappingNone,
        GamepadMappingStandard,
        GamepadMappingXRStandard,
    }

    /// `mojom::GamepadHand`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum GamepadHand {
        GamepadHandNone,
        GamepadHandLeft,
        GamepadHandRight,
    }

    /// `mojom::GamepadQuaternionDataView`.
    pub trait GamepadQuaternionDataView {
        fn x(&self) -> f32;
        fn y(&self) -> f32;
        fn z(&self) -> f32;
        fn w(&self) -> f32;
    }

    /// `mojom::GamepadVectorDataView`.
    pub trait GamepadVectorDataView {
        fn x(&self) -> f32;
        fn y(&self) -> f32;
        fn z(&self) -> f32;
    }

    /// `mojom::GamepadButtonDataView`. `read_type` is false for a value that
    /// the enum does not have.
    pub trait GamepadButtonDataView {
        fn pressed(&self) -> bool;
        fn touched(&self) -> bool;
        fn value(&self) -> f64;
        fn read_type(&self) -> Option<GamepadButtonType>;
    }

    /// `mojom::GamepadHapticActuatorDataView`.
    pub trait GamepadHapticActuatorDataView {
        fn read_type(&self) -> Option<GamepadHapticActuatorType>;
    }

    /// `mojom::GamepadTouchDataView`.
    pub trait GamepadTouchDataView {
        fn touch_id(&self) -> u32;
        fn surface_id(&self) -> u8;
        fn x(&self) -> f32;
        fn y(&self) -> f32;
        fn has_surface_dimensions(&self) -> bool;
        fn surface_width(&self) -> u32;
        fn surface_height(&self) -> u32;
    }

    /// `mojom::GamepadPoseDataView`. Each `read_*` fills the nested struct and
    /// returns false when the message is rejected.
    pub trait GamepadPoseDataView {
        fn read_orientation(&self, out: &mut GamepadQuaternion) -> bool;
        fn read_position(&self, out: &mut GamepadVector) -> bool;
        fn read_angular_velocity(&self, out: &mut GamepadVector) -> bool;
        fn read_linear_velocity(&self, out: &mut GamepadVector) -> bool;
        fn read_angular_acceleration(&self, out: &mut GamepadVector) -> bool;
        fn read_linear_acceleration(&self, out: &mut GamepadVector) -> bool;
    }

    /// `mojom::GamepadDataView`. The array readers return the number of
    /// elements that were written to the start of `out`, or `None` when the
    /// array does not fit in `out` or the message is rejected.
    pub trait GamepadDataView {
        fn connected(&self) -> bool;
        fn timestamp(&self) -> i64;
        fn read_id(&self, out: &mut [u16]) -> Option<usize>;
        fn read_axes(&self, out: &mut [f64]) -> Option<usize>;
        fn read_buttons(&self, out: &mut Vec<GamepadButton>) -> bool;
        fn read_vibration_actuator(&self, out: &mut GamepadHapticActuator) -> bool;
        fn read_mapping(&self) -> Option<GamepadMapping>;
        fn read_pose(&self, out: &mut GamepadPose) -> bool;
        fn read_touch_events(&self, out: &mut Vec<GamepadTouch>) -> bool;
        fn read_hand(&self) -> Option<GamepadHand>;
        fn display_id(&self) -> u32;
    }
}

/// `StructTraits<mojom::GamepadQuaternionDataView, GamepadQuaternion>`.
pub struct GamepadQuaternionTraits;

impl GamepadQuaternionTraits {
    pub const fn is_null(r: &GamepadQuaternion) -> bool {
        !r.not_null
    }

    pub fn set_to_null(out: &mut GamepadQuaternion) {
        *out = GamepadQuaternion::default();
        out.not_null = false;
    }

    pub const fn x(r: &GamepadQuaternion) -> f32 {
        r.x
    }

    pub const fn y(r: &GamepadQuaternion) -> f32 {
        r.y
    }

    pub const fn z(r: &GamepadQuaternion) -> f32 {
        r.z
    }

    pub const fn w(r: &GamepadQuaternion) -> f32 {
        r.w
    }

    pub fn read(data: &dyn mojom::GamepadQuaternionDataView, out: &mut GamepadQuaternion) -> bool {
        out.not_null = true;
        out.x = data.x();
        out.y = data.y();
        out.z = data.z();
        out.w = data.w();
        true
    }
}

/// `StructTraits<mojom::GamepadVectorDataView, GamepadVector>`.
pub struct GamepadVectorTraits;

impl GamepadVectorTraits {
    pub const fn is_null(r: &GamepadVector) -> bool {
        !r.not_null
    }

    pub fn set_to_null(out: &mut GamepadVector) {
        *out = GamepadVector::default();
        out.not_null = false;
    }

    pub const fn x(r: &GamepadVector) -> f32 {
        r.x
    }

    pub const fn y(r: &GamepadVector) -> f32 {
        r.y
    }

    pub const fn z(r: &GamepadVector) -> f32 {
        r.z
    }

    pub fn read(data: &dyn mojom::GamepadVectorDataView, out: &mut GamepadVector) -> bool {
        out.not_null = true;
        out.x = data.x();
        out.y = data.y();
        out.z = data.z();
        true
    }
}

/// `EnumTraits<mojom::GamepadButtonType, GamepadButtonType>`.
pub struct GamepadButtonTypeTraits;

impl GamepadButtonTypeTraits {
    pub const fn to_mojom(input: GamepadButtonType) -> mojom::GamepadButtonType {
        match input {
            GamepadButtonType::NonStandard => {
                mojom::GamepadButtonType::GamepadButtonTypeNonStandard
            }
            GamepadButtonType::Standard => mojom::GamepadButtonType::GamepadButtonTypeStandard,
            GamepadButtonType::Trackpad => mojom::GamepadButtonType::GamepadButtonTypeTrackpad,
        }
    }

    pub const fn from_mojom(input: mojom::GamepadButtonType) -> GamepadButtonType {
        match input {
            mojom::GamepadButtonType::GamepadButtonTypeNonStandard => {
                GamepadButtonType::NonStandard
            }
            mojom::GamepadButtonType::GamepadButtonTypeStandard => GamepadButtonType::Standard,
            mojom::GamepadButtonType::GamepadButtonTypeTrackpad => GamepadButtonType::Trackpad,
        }
    }
}

/// `StructTraits<mojom::GamepadButtonDataView, GamepadButton>`.
pub struct GamepadButtonTraits;

impl GamepadButtonTraits {
    pub const fn pressed(r: &GamepadButton) -> bool {
        r.pressed
    }

    pub const fn touched(r: &GamepadButton) -> bool {
        r.touched
    }

    pub const fn value(r: &GamepadButton) -> f64 {
        r.value
    }

    pub const fn button_type(r: &GamepadButton) -> GamepadButtonType {
        r.r#type
    }

    pub fn read(data: &dyn mojom::GamepadButtonDataView, out: &mut GamepadButton) -> bool {
        out.pressed = data.pressed();
        out.touched = data.touched();
        out.value = data.value();
        match data.read_type() {
            Some(button_type) => {
                out.r#type = GamepadButtonTypeTraits::from_mojom(button_type);
                true
            }
            None => false,
        }
    }
}

/// `EnumTraits<mojom::GamepadHapticActuatorType, GamepadHapticActuatorType>`.
pub struct GamepadHapticActuatorTypeTraits;

impl GamepadHapticActuatorTypeTraits {
    pub const fn to_mojom(input: GamepadHapticActuatorType) -> mojom::GamepadHapticActuatorType {
        match input {
            GamepadHapticActuatorType::Vibration => {
                mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeVibration
            }
            GamepadHapticActuatorType::DualRumble => {
                mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeDualRumble
            }
            GamepadHapticActuatorType::TriggerRumble => {
                mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeTriggerRumble
            }
        }
    }

    pub const fn from_mojom(input: mojom::GamepadHapticActuatorType) -> GamepadHapticActuatorType {
        match input {
            mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeVibration => {
                GamepadHapticActuatorType::Vibration
            }
            mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeDualRumble => {
                GamepadHapticActuatorType::DualRumble
            }
            mojom::GamepadHapticActuatorType::GamepadHapticActuatorTypeTriggerRumble => {
                GamepadHapticActuatorType::TriggerRumble
            }
        }
    }
}

/// `StructTraits<mojom::GamepadHapticActuatorDataView, GamepadHapticActuator>`.
pub struct GamepadHapticActuatorTraits;

impl GamepadHapticActuatorTraits {
    pub const fn is_null(r: &GamepadHapticActuator) -> bool {
        !r.not_null
    }

    pub fn set_to_null(out: &mut GamepadHapticActuator) {
        *out = GamepadHapticActuator::default();
        out.not_null = false;
    }

    pub const fn actuator_type(r: &GamepadHapticActuator) -> GamepadHapticActuatorType {
        r.r#type
    }

    pub fn read(
        data: &dyn mojom::GamepadHapticActuatorDataView,
        out: &mut GamepadHapticActuator,
    ) -> bool {
        out.not_null = true;
        match data.read_type() {
            Some(actuator_type) => {
                out.r#type = GamepadHapticActuatorTypeTraits::from_mojom(actuator_type);
                true
            }
            None => false,
        }
    }
}

/// `StructTraits<mojom::GamepadPoseDataView, GamepadPose>`.
pub struct GamepadPoseTraits;

impl GamepadPoseTraits {
    pub const fn is_null(r: &GamepadPose) -> bool {
        !r.not_null
    }

    pub fn set_to_null(out: &mut GamepadPose) {
        *out = GamepadPose::default();
        out.not_null = false;
    }

    pub const fn orientation(r: &GamepadPose) -> &GamepadQuaternion {
        &r.orientation
    }

    pub const fn position(r: &GamepadPose) -> &GamepadVector {
        &r.position
    }

    pub const fn angular_velocity(r: &GamepadPose) -> &GamepadVector {
        &r.angular_velocity
    }

    pub const fn linear_velocity(r: &GamepadPose) -> &GamepadVector {
        &r.linear_velocity
    }

    pub const fn angular_acceleration(r: &GamepadPose) -> &GamepadVector {
        &r.angular_acceleration
    }

    pub const fn linear_acceleration(r: &GamepadPose) -> &GamepadVector {
        &r.linear_acceleration
    }

    pub fn read(data: &dyn mojom::GamepadPoseDataView, out: &mut GamepadPose) -> bool {
        out.not_null = true;
        if !data.read_orientation(&mut out.orientation) {
            return false;
        }
        out.has_orientation = out.orientation.not_null;
        if !data.read_position(&mut out.position) {
            return false;
        }
        out.has_position = out.position.not_null;
        if !data.read_angular_velocity(&mut out.angular_velocity) {
            return false;
        }
        if !data.read_linear_velocity(&mut out.linear_velocity) {
            return false;
        }
        if !data.read_angular_acceleration(&mut out.angular_acceleration) {
            return false;
        }
        if !data.read_linear_acceleration(&mut out.linear_acceleration) {
            return false;
        }
        true
    }
}

/// `EnumTraits<mojom::GamepadMapping, GamepadMapping>`.
pub struct GamepadMappingTraits;

impl GamepadMappingTraits {
    pub const fn to_mojom(input: GamepadMapping) -> mojom::GamepadMapping {
        match input {
            GamepadMapping::None => mojom::GamepadMapping::GamepadMappingNone,
            GamepadMapping::Standard => mojom::GamepadMapping::GamepadMappingStandard,
            GamepadMapping::XrStandard => mojom::GamepadMapping::GamepadMappingXRStandard,
        }
    }

    pub const fn from_mojom(input: mojom::GamepadMapping) -> GamepadMapping {
        match input {
            mojom::GamepadMapping::GamepadMappingNone => GamepadMapping::None,
            mojom::GamepadMapping::GamepadMappingStandard => GamepadMapping::Standard,
            mojom::GamepadMapping::GamepadMappingXRStandard => GamepadMapping::XrStandard,
        }
    }
}

/// `StructTraits<mojom::GamepadTouchDataView, GamepadTouch>`.
pub struct GamepadTouchTraits;

impl GamepadTouchTraits {
    pub const fn touch_id(r: &GamepadTouch) -> u32 {
        r.touch_id
    }

    pub const fn surface_id(r: &GamepadTouch) -> u8 {
        r.surface_id
    }

    pub const fn has_surface_dimensions(r: &GamepadTouch) -> bool {
        r.has_surface_dimensions
    }

    pub const fn x(r: &GamepadTouch) -> f32 {
        r.x
    }

    pub const fn y(r: &GamepadTouch) -> f32 {
        r.y
    }

    pub const fn surface_width(r: &GamepadTouch) -> u32 {
        r.surface_width
    }

    pub const fn surface_height(r: &GamepadTouch) -> u32 {
        r.surface_height
    }

    pub fn read(data: &dyn mojom::GamepadTouchDataView, out: &mut GamepadTouch) -> bool {
        out.touch_id = data.touch_id();
        out.surface_id = data.surface_id();
        out.x = data.x();
        out.y = data.y();
        out.has_surface_dimensions = data.has_surface_dimensions();
        out.surface_width = data.surface_width();
        out.surface_height = data.surface_height();
        true
    }
}

/// `EnumTraits<mojom::GamepadHand, GamepadHand>`.
pub struct GamepadHandTraits;

impl GamepadHandTraits {
    pub const fn to_mojom(input: GamepadHand) -> mojom::GamepadHand {
        match input {
            GamepadHand::None => mojom::GamepadHand::GamepadHandNone,
            GamepadHand::Left => mojom::GamepadHand::GamepadHandLeft,
            GamepadHand::Right => mojom::GamepadHand::GamepadHandRight,
        }
    }

    pub const fn from_mojom(input: mojom::GamepadHand) -> GamepadHand {
        match input {
            mojom::GamepadHand::GamepadHandNone => GamepadHand::None,
            mojom::GamepadHand::GamepadHandLeft => GamepadHand::Left,
            mojom::GamepadHand::GamepadHandRight => GamepadHand::Right,
        }
    }
}

/// `StructTraits<mojom::GamepadDataView, Gamepad>`.
pub struct GamepadTraits;

impl GamepadTraits {
    /// The id, up to the first zero or the cap, whichever comes first.
    pub fn id(r: &Gamepad) -> &[u16] {
        let id_length =
            r.id.iter()
                .take(ID_LENGTH_CAP)
                .position(|&character| character == 0)
                .unwrap_or(ID_LENGTH_CAP);
        &r.id[..id_length]
    }

    pub const fn connected(r: &Gamepad) -> bool {
        r.connected
    }

    pub const fn timestamp(r: &Gamepad) -> i64 {
        r.timestamp
    }

    /// The axes in use. A length above the cap is cut to the cap.
    pub fn axes(r: &Gamepad) -> &[f64] {
        let length = (r.axes_length as usize).min(r.axes.len());
        &r.axes[..length]
    }

    /// The buttons in use. A length above the cap is cut to the cap.
    pub fn buttons(r: &Gamepad) -> &[GamepadButton] {
        let length = (r.buttons_length as usize).min(BUTTONS_LENGTH_CAP);
        &r.buttons[..length]
    }

    pub const fn vibration_actuator(r: &Gamepad) -> &GamepadHapticActuator {
        &r.vibration_actuator
    }

    pub const fn pose(r: &Gamepad) -> &GamepadPose {
        &r.pose
    }

    /// The touch events in use. A length above the cap is cut to the cap.
    pub fn touch_events(r: &Gamepad) -> &[GamepadTouch] {
        let length = (r.touch_events_length as usize).min(TOUCH_EVENTS_LENGTH_CAP);
        &r.touch_events[..length]
    }

    pub const fn hand(r: &Gamepad) -> &GamepadHand {
        &r.hand
    }

    pub const fn display_id(r: &Gamepad) -> u32 {
        r.display_id
    }

    pub const fn mapping(r: &Gamepad) -> &GamepadMapping {
        &r.mapping
    }

    /// `Read`. Returns false when the message is rejected. Fields that the
    /// message does not carry, such as `axes_used`, keep their values in `out`.
    ///
    /// A list longer than the cap of its array is rejected, where the C++
    /// copies it into the array with a CHECK.
    pub fn read(data: &dyn mojom::GamepadDataView, out: &mut Gamepad) -> bool {
        out.connected = data.connected();
        if data.read_id(&mut out.id).is_none() {
            return false;
        }
        out.timestamp = data.timestamp();

        let Some(axes_length) = data.read_axes(&mut out.axes) else {
            return false;
        };
        out.axes_length = axes_length as u32;

        let mut buttons_vector = Vec::new();
        if !data.read_buttons(&mut buttons_vector) {
            return false;
        }
        if buttons_vector.len() > BUTTONS_LENGTH_CAP {
            return false;
        }
        out.buttons_length = buttons_vector.len() as u32;
        for (slot, button) in out.buttons.iter_mut().zip(buttons_vector) {
            *slot = button;
        }

        if !data.read_vibration_actuator(&mut out.vibration_actuator) {
            return false;
        }
        let Some(mapping) = data.read_mapping() else {
            return false;
        };
        out.mapping = GamepadMappingTraits::from_mojom(mapping);
        if !data.read_pose(&mut out.pose) {
            return false;
        }

        let mut touch_events_vector = Vec::new();
        if !data.read_touch_events(&mut touch_events_vector) {
            return false;
        }
        if touch_events_vector.len() > TOUCH_EVENTS_LENGTH_CAP {
            return false;
        }
        out.touch_events_length = touch_events_vector.len() as u32;
        for (slot, touch) in out.touch_events.iter_mut().zip(touch_events_vector) {
            *slot = touch;
        }

        let Some(hand) = data.read_hand() else {
            return false;
        };
        out.hand = GamepadHandTraits::from_mojom(hand);
        out.display_id = data.display_id();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::mojom;
    use super::{
        GamepadButtonTraits, GamepadButtonTypeTraits, GamepadHandTraits,
        GamepadHapticActuatorTraits, GamepadHapticActuatorTypeTraits, GamepadMappingTraits,
        GamepadPoseTraits, GamepadQuaternionTraits, GamepadTouchTraits, GamepadTraits,
        GamepadVectorTraits,
    };
    use chromeos_ash_s37::gamepad::{
        Gamepad, GamepadButton, GamepadHand, GamepadHapticActuator, GamepadMapping, GamepadPose,
        GamepadQuaternion, GamepadTouch, GamepadVector,
    };

    /// The data view of a `Gamepad` as the serializer writes it. The values
    /// are not encoded, so the test checks the `Read` logic, not the wire format.
    struct WireGamepad<'a>(&'a Gamepad);
    struct WireQuaternion<'a>(&'a GamepadQuaternion);
    struct WireVector<'a>(&'a GamepadVector);
    struct WireButton<'a>(&'a GamepadButton);
    struct WireHapticActuator<'a>(&'a GamepadHapticActuator);
    struct WireTouch<'a>(&'a GamepadTouch);
    struct WirePose<'a>(&'a GamepadPose);

    /// Copies `source` into the start of `out`, failing when it does not fit.
    fn copy_into<X: Copy>(out: &mut [X], source: &[X]) -> Option<usize> {
        if source.len() > out.len() {
            return None;
        }
        for (slot, value) in out.iter_mut().zip(source) {
            *slot = *value;
        }
        Some(source.len())
    }

    impl mojom::GamepadQuaternionDataView for WireQuaternion<'_> {
        fn x(&self) -> f32 {
            self.0.x
        }
        fn y(&self) -> f32 {
            self.0.y
        }
        fn z(&self) -> f32 {
            self.0.z
        }
        fn w(&self) -> f32 {
            self.0.w
        }
    }

    impl mojom::GamepadVectorDataView for WireVector<'_> {
        fn x(&self) -> f32 {
            self.0.x
        }
        fn y(&self) -> f32 {
            self.0.y
        }
        fn z(&self) -> f32 {
            self.0.z
        }
    }

    impl mojom::GamepadButtonDataView for WireButton<'_> {
        fn pressed(&self) -> bool {
            self.0.pressed
        }
        fn touched(&self) -> bool {
            self.0.touched
        }
        fn value(&self) -> f64 {
            self.0.value
        }
        fn read_type(&self) -> Option<mojom::GamepadButtonType> {
            Some(GamepadButtonTypeTraits::to_mojom(self.0.r#type))
        }
    }

    impl mojom::GamepadHapticActuatorDataView for WireHapticActuator<'_> {
        fn read_type(&self) -> Option<mojom::GamepadHapticActuatorType> {
            Some(GamepadHapticActuatorTypeTraits::to_mojom(self.0.r#type))
        }
    }

    impl mojom::GamepadTouchDataView for WireTouch<'_> {
        fn touch_id(&self) -> u32 {
            self.0.touch_id
        }
        fn surface_id(&self) -> u8 {
            self.0.surface_id
        }
        fn x(&self) -> f32 {
            self.0.x
        }
        fn y(&self) -> f32 {
            self.0.y
        }
        fn has_surface_dimensions(&self) -> bool {
            self.0.has_surface_dimensions
        }
        fn surface_width(&self) -> u32 {
            self.0.surface_width
        }
        fn surface_height(&self) -> u32 {
            self.0.surface_height
        }
    }

    /// A null nested struct is sent as null, and a non-null one is read with
    /// its own traits.
    impl mojom::GamepadPoseDataView for WirePose<'_> {
        fn read_orientation(&self, out: &mut GamepadQuaternion) -> bool {
            if GamepadQuaternionTraits::is_null(&self.0.orientation) {
                GamepadQuaternionTraits::set_to_null(out);
                return true;
            }
            GamepadQuaternionTraits::read(&WireQuaternion(&self.0.orientation), out)
        }
        fn read_position(&self, out: &mut GamepadVector) -> bool {
            read_vector(&self.0.position, out)
        }
        fn read_angular_velocity(&self, out: &mut GamepadVector) -> bool {
            read_vector(&self.0.angular_velocity, out)
        }
        fn read_linear_velocity(&self, out: &mut GamepadVector) -> bool {
            read_vector(&self.0.linear_velocity, out)
        }
        fn read_angular_acceleration(&self, out: &mut GamepadVector) -> bool {
            read_vector(&self.0.angular_acceleration, out)
        }
        fn read_linear_acceleration(&self, out: &mut GamepadVector) -> bool {
            read_vector(&self.0.linear_acceleration, out)
        }
    }

    fn read_vector(source: &GamepadVector, out: &mut GamepadVector) -> bool {
        if GamepadVectorTraits::is_null(source) {
            GamepadVectorTraits::set_to_null(out);
            return true;
        }
        GamepadVectorTraits::read(&WireVector(source), out)
    }

    impl mojom::GamepadDataView for WireGamepad<'_> {
        fn connected(&self) -> bool {
            GamepadTraits::connected(self.0)
        }
        fn timestamp(&self) -> i64 {
            GamepadTraits::timestamp(self.0)
        }
        fn read_id(&self, out: &mut [u16]) -> Option<usize> {
            copy_into(out, GamepadTraits::id(self.0))
        }
        fn read_axes(&self, out: &mut [f64]) -> Option<usize> {
            copy_into(out, GamepadTraits::axes(self.0))
        }
        fn read_buttons(&self, out: &mut Vec<GamepadButton>) -> bool {
            out.clear();
            for button in GamepadTraits::buttons(self.0) {
                let mut read = GamepadButton::default();
                if !GamepadButtonTraits::read(&WireButton(button), &mut read) {
                    return false;
                }
                out.push(read);
            }
            true
        }
        fn read_vibration_actuator(&self, out: &mut GamepadHapticActuator) -> bool {
            let source = GamepadTraits::vibration_actuator(self.0);
            if GamepadHapticActuatorTraits::is_null(source) {
                GamepadHapticActuatorTraits::set_to_null(out);
                return true;
            }
            GamepadHapticActuatorTraits::read(&WireHapticActuator(source), out)
        }
        fn read_mapping(&self) -> Option<mojom::GamepadMapping> {
            Some(GamepadMappingTraits::to_mojom(*GamepadTraits::mapping(
                self.0,
            )))
        }
        fn read_pose(&self, out: &mut GamepadPose) -> bool {
            let source = GamepadTraits::pose(self.0);
            if GamepadPoseTraits::is_null(source) {
                GamepadPoseTraits::set_to_null(out);
                return true;
            }
            GamepadPoseTraits::read(&WirePose(source), out)
        }
        fn read_touch_events(&self, out: &mut Vec<GamepadTouch>) -> bool {
            out.clear();
            for touch in GamepadTraits::touch_events(self.0) {
                let mut read = GamepadTouch::default();
                if !GamepadTouchTraits::read(&WireTouch(touch), &mut read) {
                    return false;
                }
                out.push(read);
            }
            true
        }
        fn read_hand(&self) -> Option<mojom::GamepadHand> {
            Some(GamepadHandTraits::to_mojom(*GamepadTraits::hand(self.0)))
        }
        fn display_id(&self) -> u32 {
            GamepadTraits::display_id(self.0)
        }
    }

    /// The gamepad that the C++ test builds with `GetWebGamepadInstance`.
    fn web_gamepad(kind: &str) -> Gamepad {
        let web_button = GamepadButton::new(true, false, 1.0);
        let web_vector = GamepadVector {
            not_null: true,
            x: 1.0,
            y: 1.0,
            z: 1.0,
        };
        let web_quaternion = GamepadQuaternion {
            not_null: true,
            x: 2.0,
            y: 2.0,
            z: 2.0,
            w: 2.0,
        };
        let mut web_pose = GamepadPose::default();
        let web_touch = GamepadTouch::default();
        match kind {
            "pose_null" => web_pose.not_null = false,
            "common" => {
                web_pose.not_null = true;
                web_pose.has_orientation = true;
                web_pose.has_position = true;
                web_pose.orientation = web_quaternion;
                web_pose.position = web_vector;
                web_pose.angular_acceleration = web_vector;
            }
            "has_orientation" => {
                web_pose.not_null = true;
                web_pose.has_orientation = true;
                web_pose.has_position = false;
                web_pose.orientation = web_quaternion;
                web_pose.angular_acceleration = web_vector;
            }
            "has_position" => {
                web_pose.not_null = true;
                web_pose.has_position = true;
                web_pose.has_orientation = false;
                web_pose.position = web_vector;
                web_pose.angular_acceleration = web_vector;
            }
            other => panic!("unknown test data {other}"),
        }

        let mut send = Gamepad {
            connected: true,
            ..Gamepad::default()
        };
        for (slot, character) in send.id.iter_mut().zip("MockStick 3000".encode_utf16()) {
            *slot = character;
        }
        send.mapping = GamepadMapping::None;
        // A value that is not the default, so that the round trip checks it.
        send.timestamp = 1_234_567;
        // Every list is full, at its cap.
        send.axes_length = send.axes.len() as u32;
        for axis in send.axes.iter_mut() {
            *axis = 1.0;
        }
        send.buttons_length = send.buttons.len() as u32;
        for button in send.buttons.iter_mut() {
            *button = web_button;
        }
        send.pose = web_pose;
        send.hand = GamepadHand::Right;
        send.display_id = 16;
        send.touch_events_length = send.touch_events.len() as u32;
        for touch in send.touch_events.iter_mut() {
            *touch = web_touch;
        }
        send
    }

    fn is_web_gamepad_button_equal(lhs: &GamepadButton, rhs: &GamepadButton) -> bool {
        lhs.pressed == rhs.pressed
            && lhs.touched == rhs.touched
            && lhs.value == rhs.value
            && lhs.r#type == rhs.r#type
    }

    fn is_web_gamepad_vector_equal(lhs: &GamepadVector, rhs: &GamepadVector) -> bool {
        (!lhs.not_null && !rhs.not_null)
            || (lhs.not_null == rhs.not_null && lhs.x == rhs.x && lhs.y == rhs.y && lhs.z == rhs.z)
    }

    fn is_web_gamepad_quaternion_equal(lhs: &GamepadQuaternion, rhs: &GamepadQuaternion) -> bool {
        (!lhs.not_null && !rhs.not_null)
            || (lhs.not_null == rhs.not_null
                && lhs.x == rhs.x
                && lhs.y == rhs.y
                && lhs.z == rhs.z
                && lhs.w == rhs.w)
    }

    fn is_web_gamepad_pose_equal(lhs: &GamepadPose, rhs: &GamepadPose) -> bool {
        if !lhs.not_null && !rhs.not_null {
            return true;
        }
        if lhs.not_null != rhs.not_null
            || lhs.has_orientation != rhs.has_orientation
            || lhs.has_position != rhs.has_position
            || !is_web_gamepad_vector_equal(&lhs.angular_velocity, &rhs.angular_velocity)
            || !is_web_gamepad_vector_equal(&lhs.linear_velocity, &rhs.linear_velocity)
            || !is_web_gamepad_vector_equal(&lhs.angular_acceleration, &rhs.angular_acceleration)
            || !is_web_gamepad_vector_equal(&lhs.linear_acceleration, &rhs.linear_acceleration)
        {
            return false;
        }
        if lhs.has_orientation
            && !is_web_gamepad_quaternion_equal(&lhs.orientation, &rhs.orientation)
        {
            return false;
        }
        if lhs.has_position && !is_web_gamepad_vector_equal(&lhs.position, &rhs.position) {
            return false;
        }
        true
    }

    fn is_web_gamepad_touch_equal(lhs: &GamepadTouch, rhs: &GamepadTouch) -> bool {
        lhs.x == rhs.x && lhs.y == rhs.y
    }

    fn is_web_gamepad_equal(send: &Gamepad, echo: &Gamepad) -> bool {
        if send.connected != echo.connected
            || send.timestamp != echo.timestamp
            || send.axes_length != echo.axes_length
            || send.buttons_length != echo.buttons_length
            || !is_web_gamepad_pose_equal(&send.pose, &echo.pose)
            || send.hand != echo.hand
            || send.display_id != echo.display_id
            || send.mapping != echo.mapping
            || send.touch_events_length != echo.touch_events_length
        {
            return false;
        }
        if send.id != echo.id || send.axes != echo.axes {
            return false;
        }
        if !send
            .buttons
            .iter()
            .zip(echo.buttons.iter())
            .all(|(lhs, rhs)| is_web_gamepad_button_equal(lhs, rhs))
        {
            return false;
        }
        send.touch_events
            .iter()
            .zip(echo.touch_events.iter())
            .all(|(lhs, rhs)| is_web_gamepad_touch_equal(lhs, rhs))
    }

    /// Serializes `input` and reads it back, as the C++ round trip does.
    fn round_trip(input: &Gamepad) -> Option<Gamepad> {
        let mut output = Gamepad::default();
        if GamepadTraits::read(&WireGamepad(input), &mut output) {
            Some(output)
        } else {
            None
        }
    }

    #[test]
    fn gamepad_common() {
        let gamepad_in = web_gamepad("common");
        let Some(gamepad_out) = round_trip(&gamepad_in) else {
            panic!("the round trip must succeed");
        };
        assert!(is_web_gamepad_equal(&gamepad_in, &gamepad_out));
    }

    #[test]
    fn gamepad_pose_has_orientation() {
        let gamepad_in = web_gamepad("has_orientation");
        let Some(gamepad_out) = round_trip(&gamepad_in) else {
            panic!("the round trip must succeed");
        };
        assert!(is_web_gamepad_equal(&gamepad_in, &gamepad_out));
    }

    #[test]
    fn gamepad_pose_has_position() {
        let gamepad_in = web_gamepad("has_position");
        let Some(gamepad_out) = round_trip(&gamepad_in) else {
            panic!("the round trip must succeed");
        };
        assert!(is_web_gamepad_equal(&gamepad_in, &gamepad_out));
    }

    #[test]
    fn gamepad_pose_null() {
        let gamepad_in = web_gamepad("pose_null");
        let Some(gamepad_out) = round_trip(&gamepad_in) else {
            panic!("the round trip must succeed");
        };
        assert!(is_web_gamepad_equal(&gamepad_in, &gamepad_out));
        assert!(!gamepad_out.pose.not_null);
    }

    #[test]
    fn id_is_cut_at_the_first_zero() {
        let gamepad = web_gamepad("common");
        assert_eq!(
            "MockStick 3000".encode_utf16().collect::<Vec<u16>>(),
            GamepadTraits::id(&gamepad).to_vec()
        );
    }

    #[test]
    fn a_rejected_nested_value_rejects_the_whole_gamepad() {
        struct RejectsPose<'a>(WireGamepad<'a>);
        impl mojom::GamepadDataView for RejectsPose<'_> {
            fn connected(&self) -> bool {
                self.0.connected()
            }
            fn timestamp(&self) -> i64 {
                self.0.timestamp()
            }
            fn read_id(&self, out: &mut [u16]) -> Option<usize> {
                self.0.read_id(out)
            }
            fn read_axes(&self, out: &mut [f64]) -> Option<usize> {
                self.0.read_axes(out)
            }
            fn read_buttons(&self, out: &mut Vec<GamepadButton>) -> bool {
                self.0.read_buttons(out)
            }
            fn read_vibration_actuator(&self, out: &mut GamepadHapticActuator) -> bool {
                self.0.read_vibration_actuator(out)
            }
            fn read_mapping(&self) -> Option<mojom::GamepadMapping> {
                self.0.read_mapping()
            }
            fn read_pose(&self, _out: &mut GamepadPose) -> bool {
                false
            }
            fn read_touch_events(&self, out: &mut Vec<GamepadTouch>) -> bool {
                self.0.read_touch_events(out)
            }
            fn read_hand(&self) -> Option<mojom::GamepadHand> {
                self.0.read_hand()
            }
            fn display_id(&self) -> u32 {
                self.0.display_id()
            }
        }
        let gamepad = web_gamepad("common");
        let mut output = Gamepad::default();
        assert!(!GamepadTraits::read(
            &RejectsPose(WireGamepad(&gamepad)),
            &mut output
        ));
    }

    #[test]
    fn enum_conversions_round_trip() {
        for mapping in [
            GamepadMapping::None,
            GamepadMapping::Standard,
            GamepadMapping::XrStandard,
        ] {
            assert_eq!(
                mapping,
                GamepadMappingTraits::from_mojom(GamepadMappingTraits::to_mojom(mapping))
            );
        }
        for hand in [GamepadHand::None, GamepadHand::Left, GamepadHand::Right] {
            assert_eq!(
                hand,
                GamepadHandTraits::from_mojom(GamepadHandTraits::to_mojom(hand))
            );
        }
    }
}
