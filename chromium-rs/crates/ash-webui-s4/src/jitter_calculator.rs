// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/ambient/ui/jitter_calculator.{h,cc}`: the jitter that moves an ambient
//! UI a few pixels at a time to prevent screen burn.

use std::fmt;

use ash_public_s1::ambient_ui_model::AmbientJitterConfig;
use chromium_base::token::{Random, SystemRandom};
use ui_gfx_s1::geometry::vector2d::Vector2d;

/// Returns 0 or 1 each time it is called: `RandomBinaryGenerator` of the C++
/// code.
pub type RandomBinaryGenerator = Box<dyn Fn() -> i32>;

/// Calculates jitter to apply to a UI with the ultimate goal of preventing
/// screen burn.
///
/// Each call to [`JitterCalculator::calculate`] moves by a fixed step in x and
/// y, the direction being decided randomly. The total displacement stays within
/// the bounds of the configuration.
pub struct JitterCalculator {
    config: AmbientJitterConfig,
    random_binary_generator: RandomBinaryGenerator,
    /// Current total translation from the original unshifted position.
    current_translation: Vector2d,
    /// `1` means a positive translation, `-1` a negative one.
    translate_x_direction: i32,
    translate_y_direction: i32,
}

impl fmt::Debug for JitterCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JitterCalculator")
            .field("config", &self.config)
            .field("current_translation", &self.current_translation)
            .field("translate_x_direction", &self.translate_x_direction)
            .field("translate_y_direction", &self.translate_y_direction)
            .finish_non_exhaustive()
    }
}

impl JitterCalculator {
    /// `JitterCalculator(config)`: the random numbers come from
    /// `base::RandIntInclusive(0, 1)`.
    pub fn new(config: AmbientJitterConfig) -> Self {
        Self::new_with_random_binary_generator(config, Box::new(|| SystemRandom.int_in(0, 1)))
    }

    /// `JitterCalculator(config, random_binary_generator)`: the constructor
    /// for tests, which injects the random numbers.
    pub fn new_with_random_binary_generator(
        config: AmbientJitterConfig,
        random_binary_generator: RandomBinaryGenerator,
    ) -> Self {
        debug_assert!(config.step_size >= 0);
        debug_assert!(config.x_min_translation <= 0);
        debug_assert!(config.x_max_translation >= 0);
        debug_assert!(config.y_min_translation <= 0);
        debug_assert!(config.y_max_translation >= 0);
        Self {
            config,
            random_binary_generator,
            current_translation: Vector2d::default(),
            translate_x_direction: 1,
            translate_y_direction: -1,
        }
    }

    /// Returns the new total translation to apply from the UI's original
    /// unshifted position (0, 0).
    pub fn calculate(&mut self) -> Vector2d {
        self.assert_current_translation_within_bounds();

        // Move the translation point randomly one step on each x/y direction.
        let x_increment = self.config.step_size * (self.random_binary_generator)();
        let y_increment = if x_increment == 0 {
            self.config.step_size
        } else {
            self.config.step_size * (self.random_binary_generator)()
        };
        self.current_translation.add_vector(&Vector2d::new(
            self.translate_x_direction * x_increment,
            self.translate_y_direction * y_increment,
        ));

        // If the translation point is out of bounds, reset it within bounds and
        // reverse the direction.
        if self.current_translation.x() < self.config.x_min_translation {
            self.translate_x_direction = 1;
            self.current_translation
                .set_x(self.config.x_min_translation);
        } else if self.current_translation.x() > self.config.x_max_translation {
            self.translate_x_direction = -1;
            self.current_translation
                .set_x(self.config.x_max_translation);
        }

        if self.current_translation.y() > self.config.y_max_translation {
            self.translate_y_direction = -1;
            self.current_translation
                .set_y(self.config.y_max_translation);
        } else if self.current_translation.y() < self.config.y_min_translation {
            self.translate_y_direction = 1;
            self.current_translation
                .set_y(self.config.y_min_translation);
        }

        self.assert_current_translation_within_bounds();
        self.current_translation
    }

    /// The configuration that was passed to the constructor.
    pub fn config(&self) -> &AmbientJitterConfig {
        &self.config
    }

    fn assert_current_translation_within_bounds(&self) {
        debug_assert!(self.current_translation.x() <= self.config.x_max_translation);
        debug_assert!(self.current_translation.x() >= self.config.x_min_translation);
        debug_assert!(self.current_translation.y() <= self.config.y_max_translation);
        debug_assert!(self.current_translation.y() >= self.config.y_min_translation);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A generator whose value the test sets, like the C++ fixture.
    struct FixedBinary {
        value: Rc<Cell<i32>>,
    }

    impl FixedBinary {
        fn generator(&self) -> RandomBinaryGenerator {
            let value = Rc::clone(&self.value);
            Box::new(move || value.get())
        }
    }

    fn fixture() -> (FixedBinary, Rc<Cell<i32>>) {
        let value = Rc::new(Cell::new(1));
        (
            FixedBinary {
                value: Rc::clone(&value),
            },
            value,
        )
    }

    #[test]
    fn calculate_honors_config() {
        let config = AmbientJitterConfig {
            step_size: 2,
            x_min_translation: -10,
            x_max_translation: 10,
            y_min_translation: -20,
            y_max_translation: 20,
        };
        let (fixed, set_random_binary) = fixture();
        let mut calculator =
            JitterCalculator::new_with_random_binary_generator(config, fixed.generator());

        let mut max_x_translation_observed = i32::MIN;
        let mut min_x_translation_observed = i32::MAX;
        let mut max_y_translation_observed = i32::MIN;
        let mut min_y_translation_observed = i32::MAX;
        let mut previous_translation = Vector2d::default();
        let mut i = 0;
        while i < 200 {
            let translation = calculator.calculate();
            let mut step = translation;
            step.subtract_vector(&previous_translation);

            max_x_translation_observed = max_x_translation_observed.max(translation.x());
            min_x_translation_observed = min_x_translation_observed.min(translation.x());
            max_y_translation_observed = max_y_translation_observed.max(translation.y());
            min_y_translation_observed = min_y_translation_observed.min(translation.y());

            assert!([0, 2, -2].contains(&step.x()));
            assert!([0, 2, -2].contains(&step.y()));
            previous_translation = translation;

            i += 1;
            set_random_binary.set(i % 2);
        }

        assert_eq!(max_x_translation_observed, 10);
        assert_eq!(min_x_translation_observed, -10);
        assert_eq!(max_y_translation_observed, 20);
        assert_eq!(min_y_translation_observed, -20);
    }

    #[test]
    fn allows_for_0_min_max_translation() {
        let config = AmbientJitterConfig {
            step_size: 2,
            x_min_translation: 0,
            x_max_translation: 10,
            y_min_translation: -20,
            y_max_translation: 0,
        };
        let (fixed, set_random_binary) = fixture();
        let mut calculator =
            JitterCalculator::new_with_random_binary_generator(config, fixed.generator());

        let mut min_x_translation_observed = i32::MAX;
        let mut max_y_translation_observed = i32::MIN;
        let mut i = 0;
        while i < 200 {
            let translation = calculator.calculate();
            min_x_translation_observed = min_x_translation_observed.min(translation.x());
            max_y_translation_observed = max_y_translation_observed.max(translation.y());

            i += 1;
            set_random_binary.set(i % 2);
        }

        assert_eq!(min_x_translation_observed, 0);
        assert_eq!(max_y_translation_observed, 0);
    }

    #[test]
    fn set_config_to_zero() {
        let config = AmbientJitterConfig {
            step_size: 0,
            ..AmbientJitterConfig::default()
        };
        let mut calculator = JitterCalculator::new(config);
        for _ in 0..200 {
            assert!(calculator.calculate().is_zero());
        }
    }

    #[test]
    fn config_returns_the_constructor_argument() {
        let config = AmbientJitterConfig::default();
        let calculator = JitterCalculator::new(config);
        assert_eq!(calculator.config(), &config);
    }
}
