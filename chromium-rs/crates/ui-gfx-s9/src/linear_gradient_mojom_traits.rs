// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/linear_gradient_mojom_traits.h` and `.cc`: the mojom
//! conversions of `gfx::LinearGradient` and its steps.
//!
//! The C++ `StructTraits` getters become plain field reads of the mojom struct,
//! so only the `Read` direction has functions here. `Read` rejects a message
//! whose step count is larger than the gradient's capacity, as C++ does.

use chromium_mojom::ui::gfx::mojom::linear_gradient as mojom;
use ui_gfx_s8::linear_gradient::{LinearGradient, Step, MAX_STEP_SIZE};

/// `StructTraits<StepDataView, LinearGradient::Step>::Read`. Always succeeds.
pub fn read_step(input: &mojom::Step) -> Step {
    Step {
        fraction: input.fraction,
        alpha: input.alpha,
    }
}

/// `StructTraits<LinearGradientDataView, LinearGradient>::Read`. Returns `None`
/// when the step count is greater than [`MAX_STEP_SIZE`]. Otherwise the first
/// `step_count` steps are added in order, and then the angle is set.
///
/// `AddStep` checks its fraction in debug builds, as the C++ `AddStep` does
/// with `DCHECK`, so a fraction outside `[0, 1]` panics in debug builds only.
pub fn read_linear_gradient(input: &mojom::LinearGradient) -> Option<LinearGradient> {
    let steps_data: [Step; MAX_STEP_SIZE] = std::array::from_fn(|i| read_step(&input.steps[i]));
    if usize::from(input.step_count) > steps_data.len() {
        return None;
    }
    let mut out = LinearGradient::new();
    for step in steps_data.iter().take(usize::from(input.step_count)) {
        out.add_step(step.fraction, step.alpha);
    }
    out.set_angle(input.angle);
    Some(out)
}

/// `StructTraits<StepDataView, LinearGradient::Step>::fraction` and `alpha`: the
/// mojom step of a gradient step.
pub fn step_to_mojom(input: &Step) -> mojom::Step {
    mojom::Step {
        fraction: input.fraction,
        alpha: input.alpha,
    }
}

/// `StructTraits<LinearGradientDataView, LinearGradient>::angle`, `step_count`
/// and `steps`: the mojom gradient of a gradient. The step count is at most
/// [`MAX_STEP_SIZE`], so it fits in the mojom `uint8`.
pub fn linear_gradient_to_mojom(input: &LinearGradient) -> mojom::LinearGradient {
    mojom::LinearGradient {
        angle: input.angle(),
        step_count: u8::try_from(input.step_count()).unwrap_or(u8::MAX),
        steps: std::array::from_fn(|i| input.steps().get(i).map(step_to_mojom).unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(step_count: u8, angle: i16) -> mojom::LinearGradient {
        let mut steps: [mojom::Step; MAX_STEP_SIZE] = Default::default();
        for (i, step) in steps.iter_mut().enumerate() {
            step.fraction = i as f32 / 10.0;
            step.alpha = (i as u8) * 10;
        }
        mojom::LinearGradient {
            angle,
            step_count,
            steps,
        }
    }

    #[test]
    fn reads_the_first_steps_and_the_angle() {
        let gradient = read_linear_gradient(&wire(2, -45)).unwrap_or_default();
        assert_eq!(gradient.angle(), -45);
        assert_eq!(gradient.step_count(), 2);
        assert_eq!(
            gradient.steps()[0],
            Step {
                fraction: 0.0,
                alpha: 0
            }
        );
        assert_eq!(
            gradient.steps()[1],
            Step {
                fraction: 0.1,
                alpha: 10
            }
        );
    }

    #[test]
    fn a_step_count_above_the_capacity_is_rejected() {
        assert!(read_linear_gradient(&wire(9, 0)).is_none());
        assert!(read_linear_gradient(&wire(8, 0)).is_some());
    }

    #[test]
    fn read_step_copies_both_fields() {
        let step = read_step(&mojom::Step {
            fraction: 0.5,
            alpha: 200,
        });
        assert_eq!(
            step,
            Step {
                fraction: 0.5,
                alpha: 200
            }
        );
    }
}
