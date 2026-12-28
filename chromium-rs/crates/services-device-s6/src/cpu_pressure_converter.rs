// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/compute_pressure/cpu_pressure_converter.h`
//! and `.cc`.
//!
//! The C++ randomization timer is replaced by `SharedRandomizationState::
//! on_timer_fired`: the owner of the state calls it once the randomization time
//! has passed. The random source is passed in, as `base::RandIntInclusive`
//! reads a global generator in C++. The C++ global `g_shared_state` pointer is
//! a thread-local `Weak` here, which is cleared when the last converter drops
//! its strong reference, as the C++ destructor clears the pointer.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_mojom::services::device::public::mojom::pressure_update::PressureState;

/// `kThresholdDelta`.
const THRESHOLD_DELTA: f64 = 0.03;
/// `kMinRandomizationTimeInSeconds`.
const MIN_RANDOMIZATION_TIME_IN_SECONDS: i32 = 120;
/// `kMaxRandomizationTimeInSeconds`.
const MAX_RANDOMIZATION_TIME_IN_SECONDS: i32 = 240;

/// One threshold per `PressureState`, from kNominal to kCritical.
pub type StateThresholds = [f64; 4];

/// `kStateBaseThresholds`.
const STATE_BASE_THRESHOLDS: StateThresholds = [
    0.6,  // kNominal
    0.75, // kFair
    0.9,  // kSerious
    1.0,  // kCritical
];

/// `kStateRandomizedThresholds`.
const STATE_RANDOMIZED_THRESHOLDS: StateThresholds = [
    0.5,  // kNominal
    0.8,  // kFair
    0.85, // kSerious
    1.0,  // kCritical
];

thread_local! {
    /// `g_shared_state`: the state that the converters on this thread share.
    static SHARED_STATE: RefCell<Weak<SharedRandomizationState>> = const { RefCell::new(Weak::new()) };
}

/// `SharedRandomizationState`: switches between the base and the randomized
/// thresholds at random times.
pub struct SharedRandomizationState {
    random: Rc<dyn Random>,
    randomization_time: Cell<TimeDelta>,
    is_randomized_thresholds_active: Cell<bool>,
    /// What the timer does when it fires: `true` activates the randomized
    /// thresholds, `false` the base thresholds.
    next_activates_randomized: Cell<bool>,
}

impl SharedRandomizationState {
    /// `SharedRandomizationState()`: starts with the base thresholds and
    /// schedules the activation of the randomized thresholds.
    fn new(random: Rc<dyn Random>) -> Self {
        let state = Self {
            random,
            randomization_time: Cell::new(TimeDelta::ZERO),
            is_randomized_thresholds_active: Cell::new(false),
            next_activates_randomized: Cell::new(true),
        };
        state.schedule_next_timer(true);
        state
    }

    /// `SharedRandomizationState::CreateOrGet`. The state is shared while a
    /// strong reference is alive. `random` is used only when it is created.
    pub fn create_or_get(random: &Rc<dyn Random>) -> Rc<Self> {
        SHARED_STATE.with(|slot| {
            if let Some(state) = slot.borrow().upgrade() {
                return state;
            }
            let state = Rc::new(Self::new(Rc::clone(random)));
            *slot.borrow_mut() = Rc::downgrade(&state);
            state
        })
    }

    /// `is_randomized_thresholds_active()`.
    pub fn is_randomized_thresholds_active(&self) -> bool {
        self.is_randomized_thresholds_active.get()
    }

    /// `randomization_time()`: the time until the timer fires.
    pub fn randomization_time(&self) -> TimeDelta {
        self.randomization_time.get()
    }

    /// `ActivateRandomizedThresholds`.
    fn activate_randomized_thresholds(&self) {
        self.is_randomized_thresholds_active.set(true);
        self.schedule_next_timer(false);
    }

    /// `ActivateBaseThresholds`.
    fn activate_base_thresholds(&self) {
        self.is_randomized_thresholds_active.set(false);
        self.schedule_next_timer(true);
    }

    /// `ScheduleNextTimer`: draws the next randomization time, and sets what
    /// the timer does when it fires.
    fn schedule_next_timer(&self, activate_randomized: bool) {
        let seconds = self.random.int_in(
            MIN_RANDOMIZATION_TIME_IN_SECONDS,
            MAX_RANDOMIZATION_TIME_IN_SECONDS,
        );
        self.randomization_time
            .set(TimeDelta::from_secs(i64::from(seconds)));
        self.next_activates_randomized.set(activate_randomized);
    }

    /// Runs the action of the randomization timer. The owner calls this once
    /// `randomization_time()` has passed.
    pub fn on_timer_fired(&self) {
        if self.next_activates_randomized.get() {
            self.activate_randomized_thresholds();
        } else {
            self.activate_base_thresholds();
        }
    }
}

/// `device::CpuPressureConverter`.
pub struct CpuPressureConverter {
    random: Rc<dyn Random>,
    shared_randomization_state: Option<Rc<SharedRandomizationState>>,
    /// Last state, stored as an index into the thresholds.
    last_state_index: usize,
}

impl CpuPressureConverter {
    /// `CpuPressureConverter()`.
    pub fn new(random: Rc<dyn Random>) -> Self {
        Self {
            random,
            shared_randomization_state: None,
            // kNominal
            last_state_index: 0,
        }
    }

    /// `state_thresholds()`: the thresholds in use, with randomization taken
    /// into account.
    pub fn state_thresholds(&self) -> &'static StateThresholds {
        if self.randomized_thresholds_active() {
            &STATE_RANDOMIZED_THRESHOLDS
        } else {
            &STATE_BASE_THRESHOLDS
        }
    }

    fn randomized_thresholds_active(&self) -> bool {
        self.shared_randomization_state
            .as_ref()
            .is_some_and(|state| state.is_randomized_thresholds_active())
    }

    /// `hysteresis_threshold_delta()`.
    pub fn hysteresis_threshold_delta(&self) -> f64 {
        THRESHOLD_DELTA
    }

    /// `EnableStateRandomizationMitigation()`.
    pub fn enable_state_randomization_mitigation(&mut self) {
        if self.shared_randomization_state.is_some() {
            return;
        }
        self.shared_randomization_state =
            Some(SharedRandomizationState::create_or_get(&self.random));
    }

    /// `DisableStateRandomizationMitigation()`.
    pub fn disable_state_randomization_mitigation(&mut self) {
        self.shared_randomization_state = None;
    }

    /// `GetRandomizationTimeForTesting()`. Zero when the mitigation is off.
    pub fn get_randomization_time_for_testing(&self) -> TimeDelta {
        self.shared_randomization_state
            .as_ref()
            .map_or(TimeDelta::ZERO, |state| state.randomization_time())
    }

    /// `CalculateState(cpu_utilization)`: the pressure state for a utilization
    /// between 0.0 and 1.0, with hysteresis.
    ///
    /// # Panics
    ///
    /// Panics if no threshold is at least `cpu_utilization`, which is
    /// `NOTREACHED()` in C++.
    pub fn calculate_state(&mut self, cpu_utilization: f64) -> PressureState {
        let thresholds = self.state_thresholds();
        // std::ranges::lower_bound: the first threshold that is not less than
        // the utilization. With NaN that is the first threshold, as in C++.
        let Some(state_index) = thresholds.iter().position(|&threshold| {
            !matches!(
                threshold.partial_cmp(&cpu_utilization),
                Some(std::cmp::Ordering::Less)
            )
        }) else {
            panic!("unexpected value: {cpu_utilization}");
        };

        // Hysteresis to avoid flip-flop between states. The threshold must
        // drop by one level, and the utilization must be below the state
        // threshold by `THRESHOLD_DELTA`, to be a lower pressure state.
        // `wrapping_sub` as the C++ `size_t` subtraction.
        if self.last_state_index.wrapping_sub(state_index) != 1
            || thresholds[state_index] - cpu_utilization >= THRESHOLD_DELTA
        {
            self.last_state_index = state_index;
        }
        pressure_state_from_index(self.last_state_index)
    }
}

/// `static_cast<mojom::PressureState>(index)`. The index is always below 4.
fn pressure_state_from_index(index: usize) -> PressureState {
    match index {
        0 => PressureState::kNominal,
        1 => PressureState::kFair,
        2 => PressureState::kSerious,
        _ => PressureState::kCritical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random source that always returns the lowest value.
    struct LowestRandom;

    impl Random for LowestRandom {
        fn next_u64(&self) -> u64 {
            0
        }
    }

    #[test]
    fn base_thresholds_are_used_until_randomization_starts() {
        let converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        assert_eq!(converter.state_thresholds(), &STATE_BASE_THRESHOLDS);
        assert_eq!(converter.hysteresis_threshold_delta(), 0.03);
        assert_eq!(
            converter.get_randomization_time_for_testing(),
            TimeDelta::ZERO
        );
    }

    #[test]
    fn randomization_time_is_within_the_range() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        converter.enable_state_randomization_mitigation();
        assert_eq!(
            converter.get_randomization_time_for_testing(),
            TimeDelta::from_secs(120)
        );
        converter.disable_state_randomization_mitigation();
        assert_eq!(
            converter.get_randomization_time_for_testing(),
            TimeDelta::ZERO
        );
    }

    #[test]
    fn randomized_thresholds_are_active_after_the_timer() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        converter.enable_state_randomization_mitigation();
        let state = converter
            .shared_randomization_state
            .clone()
            .expect("enabled");
        state.on_timer_fired();
        assert_eq!(converter.state_thresholds(), &STATE_RANDOMIZED_THRESHOLDS);
        state.on_timer_fired();
        assert_eq!(converter.state_thresholds(), &STATE_BASE_THRESHOLDS);
    }

    #[test]
    fn calculate_state_moves_up_by_threshold() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        assert_eq!(converter.calculate_state(0.1), PressureState::kNominal);
        assert_eq!(converter.calculate_state(0.7), PressureState::kFair);
        assert_eq!(converter.calculate_state(0.95), PressureState::kCritical);
    }

    #[test]
    fn calculate_state_needs_the_delta_to_drop() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        assert_eq!(converter.calculate_state(0.95), PressureState::kCritical);
        // One level down, but within the delta of the 0.9 threshold: stays.
        assert_eq!(converter.calculate_state(0.88), PressureState::kCritical);
        // Below the delta: moves down.
        assert_eq!(converter.calculate_state(0.5), PressureState::kNominal);
    }

    #[test]
    fn nan_is_the_first_threshold() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        assert_eq!(converter.calculate_state(f64::NAN), PressureState::kNominal);
    }

    /// Runs the randomization timer of the shared state of `converter`, as the
    /// C++ test fast-forwards mock time by `GetRandomizationTimeForTesting()`.
    fn fire_timer(converter: &CpuPressureConverter) {
        converter
            .shared_randomization_state
            .as_ref()
            .expect("the mitigation is enabled")
            .on_timer_fired();
    }

    /// `CpuPressureConverterTest.CalculateStateValueTooLarge`.
    #[test]
    #[should_panic(expected = "unexpected value: 1.1")]
    fn calculate_state_value_too_large() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        converter.calculate_state(1.1);
    }

    /// `CpuPressureConverterTest.CheckCalculateStateHysteresisUp`.
    #[test]
    fn check_calculate_state_hysteresis_up() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        let states = [0.3, 0.7, 0.8, 1.0].map(|s| converter.calculate_state(s));
        assert_eq!(
            states,
            [
                PressureState::kNominal,
                PressureState::kFair,
                PressureState::kSerious,
                PressureState::kCritical,
            ]
        );
    }

    /// `CpuPressureConverterTest.CheckCalculateStateHysteresisDown`.
    #[test]
    fn check_calculate_state_hysteresis_down() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        let states = [1.0, 0.85, 0.70, 0.55].map(|s| converter.calculate_state(s));
        assert_eq!(
            states,
            [
                PressureState::kCritical,
                PressureState::kSerious,
                PressureState::kFair,
                PressureState::kNominal,
            ]
        );
    }

    /// `CpuPressureConverterTest.CheckCalculateStateHysteresisDownByDelta`.
    #[test]
    fn check_calculate_state_hysteresis_down_by_delta() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        let states = [0.95, 0.88, 0.73, 0.56].map(|s| converter.calculate_state(s));
        assert_eq!(
            states,
            [
                PressureState::kCritical,
                PressureState::kCritical,
                PressureState::kFair,
                PressureState::kNominal,
            ]
        );
    }

    /// `CpuPressureConverterTest.CheckCalculateStateHysteresisDownByDeltaTwoStates`.
    #[test]
    fn check_calculate_state_hysteresis_down_by_delta_two_states() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        let states = [0.95, 0.73, 0.58].map(|s| converter.calculate_state(s));
        assert_eq!(
            states,
            [
                PressureState::kCritical,
                PressureState::kFair,
                PressureState::kFair,
            ]
        );
    }

    /// `CpuPressureConverterTest.CheckCalculateStateHysteresisUpByDeltaTwoStates`.
    #[test]
    fn check_calculate_state_hysteresis_up_by_delta_two_states() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        let states = [0.6, 0.62, 0.77, 0.91].map(|s| converter.calculate_state(s));
        assert_eq!(
            states,
            [
                PressureState::kNominal,
                PressureState::kFair,
                PressureState::kSerious,
                PressureState::kCritical,
            ]
        );
    }

    /// `CpuPressureConverterTest.CheckBreakCalibrationMitigation`.
    #[test]
    fn check_break_calibration_mitigation() {
        let mut converter = CpuPressureConverter::new(Rc::new(LowestRandom));
        converter.enable_state_randomization_mitigation();

        assert_eq!(converter.calculate_state(0.86), PressureState::kSerious);

        // First transition: switch to randomized thresholds.
        fire_timer(&converter);
        assert_eq!(converter.calculate_state(0.86), PressureState::kCritical);
        // Second transition: switch back to base thresholds.
        fire_timer(&converter);
        assert_eq!(converter.calculate_state(0.86), PressureState::kSerious);
    }

    /// `CpuPressureConverterTest.BreakCalibrationMitigationSharedAcrossInstances`.
    #[test]
    fn break_calibration_mitigation_shared_across_instances() {
        let random: Rc<dyn Random> = Rc::new(LowestRandom);
        let mut converter = CpuPressureConverter::new(Rc::clone(&random));
        let mut converter2 = CpuPressureConverter::new(random);

        converter.enable_state_randomization_mitigation();
        converter2.enable_state_randomization_mitigation();

        // 0.55 is nominal with the base thresholds, and fair with the
        // randomized ones.
        assert_eq!(converter.calculate_state(0.55), PressureState::kNominal);
        assert_eq!(converter2.calculate_state(0.55), PressureState::kNominal);

        // Both converters switch to the randomized thresholds together.
        fire_timer(&converter);
        assert_eq!(converter.calculate_state(0.55), PressureState::kFair);
        assert_eq!(converter2.calculate_state(0.55), PressureState::kFair);

        // Both switch back to the base thresholds together.
        fire_timer(&converter);
        assert_eq!(converter.calculate_state(0.55), PressureState::kNominal);
        assert_eq!(converter2.calculate_state(0.55), PressureState::kNominal);
    }

    /// `CpuPressureConverterTest.BreakCalibrationMitigationSharedStateLifecycle`.
    #[test]
    fn break_calibration_mitigation_shared_state_lifecycle() {
        let random: Rc<dyn Random> = Rc::new(LowestRandom);
        let mut converter1 = CpuPressureConverter::new(Rc::clone(&random));
        let mut converter2 = CpuPressureConverter::new(Rc::clone(&random));

        converter1.enable_state_randomization_mitigation();
        converter2.enable_state_randomization_mitigation();

        // Dropping converter1 keeps the shared state alive for converter2.
        drop(converter1);
        assert_eq!(converter2.calculate_state(0.55), PressureState::kNominal);

        // Dropping the last converter releases the shared state.
        drop(converter2);

        // A new converter starts with base thresholds and a new timer.
        let mut converter3 = CpuPressureConverter::new(random);
        converter3.enable_state_randomization_mitigation();
        assert_eq!(converter3.calculate_state(0.55), PressureState::kNominal);
        fire_timer(&converter3);
        assert_eq!(converter3.calculate_state(0.55), PressureState::kFair);
    }
}
