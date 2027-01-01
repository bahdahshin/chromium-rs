// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/prediction/kalman_filter.{h,cc}`.
//!
//! The C++ uses `gfx::Matrix3F` and `gfx::Vector3dF`, which are single
//! precision. The matrix is a private type here, with the same single precision
//! arithmetic, because `gfx::Matrix3F` is not ported yet. The vector is
//! `ui_gfx_s3::geometry::vector3d_f::Vector3dF`.

use ui_gfx_s3::geometry::vector3d_f::{dot_product, scale_vector3d_uniform, Vector3dF};

/// Number of observations after which the filter is stable.
const STABLE_ITER_NUM: u32 = 4;
const SIGMA_PROCESS: f64 = 0.01;
const SIGMA_MEASUREMENT: f64 = 1.0;

/// A 3x3 single precision matrix, stored row by row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Matrix3F {
    data: [f32; 9],
}

impl Matrix3F {
    const fn zeros() -> Self {
        Matrix3F { data: [0.0; 9] }
    }

    const fn identity() -> Self {
        Matrix3F {
            data: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }
    }

    /// `gfx::Matrix3F::FromOuterProduct`: the matrix `a * bt^T`.
    fn from_outer_product(a: &Vector3dF, bt: &Vector3dF) -> Self {
        Matrix3F {
            data: [
                a.x() * bt.x(),
                a.x() * bt.y(),
                a.x() * bt.z(),
                a.y() * bt.x(),
                a.y() * bt.y(),
                a.y() * bt.z(),
                a.z() * bt.x(),
                a.z() * bt.y(),
                a.z() * bt.z(),
            ],
        }
    }

    fn get(&self, row: usize, column: usize) -> f32 {
        self.data[row * 3 + column]
    }

    fn row(&self, row: usize) -> Vector3dF {
        Vector3dF::new(self.get(row, 0), self.get(row, 1), self.get(row, 2))
    }

    fn column(&self, column: usize) -> Vector3dF {
        Vector3dF::new(
            self.get(0, column),
            self.get(1, column),
            self.get(2, column),
        )
    }

    fn transpose(&self) -> Self {
        Matrix3F {
            data: [
                self.get(0, 0),
                self.get(1, 0),
                self.get(2, 0),
                self.get(0, 1),
                self.get(1, 1),
                self.get(2, 1),
                self.get(0, 2),
                self.get(1, 2),
                self.get(2, 2),
            ],
        }
    }

    fn add(&self, rhs: &Matrix3F) -> Self {
        let mut result = Matrix3F::zeros();
        for (out, (a, b)) in result
            .data
            .iter_mut()
            .zip(self.data.iter().zip(rhs.data.iter()))
        {
            *out = a + b;
        }
        result
    }

    fn sub(&self, rhs: &Matrix3F) -> Self {
        let mut result = Matrix3F::zeros();
        for (out, (a, b)) in result
            .data
            .iter_mut()
            .zip(self.data.iter().zip(rhs.data.iter()))
        {
            *out = a - b;
        }
        result
    }
}

/// `gfx::MatrixProduct` of two matrices.
fn matrix_product(lhs: &Matrix3F, rhs: &Matrix3F) -> Matrix3F {
    let mut result = Matrix3F::zeros();
    for i in 0..3 {
        for j in 0..3 {
            result.data[i * 3 + j] = dot_product(&lhs.row(i), &rhs.column(j));
        }
    }
    result
}

/// `gfx::MatrixProduct` of a matrix and a vector.
fn matrix_product_vector(lhs: &Matrix3F, rhs: &Vector3dF) -> Vector3dF {
    Vector3dF::new(
        dot_product(&lhs.row(0), rhs),
        dot_product(&lhs.row(1), rhs),
        dot_product(&lhs.row(2), rhs),
    )
}

/// The state transition matrix for a time step of `dt` seconds.
fn get_state_transition(dt: f64) -> Matrix3F {
    Matrix3F {
        data: [
            1.0,
            dt as f32,
            (0.5 * dt * dt) as f32,
            0.0,
            1.0,
            dt as f32,
            0.0,
            0.0,
            1.0,
        ],
    }
}

/// The process noise covariance for a time step of `dt` seconds.
fn get_process_noise(dt: f64) -> Matrix3F {
    let process_noise = Vector3dF::new((0.5 * dt * dt) as f32, dt as f32, 1.0);
    let scaled = scale_vector3d_uniform(&process_noise, SIGMA_PROCESS as f32);
    Matrix3F::from_outer_product(&process_noise, &scaled)
}

/// Estimates position, velocity and acceleration of a one dimensional signal
/// from noisy observations.
#[derive(Clone, Debug)]
pub struct KalmanFilter {
    state_estimation: Vector3dF,
    error_covariance_matrix: Matrix3F,
    state_transition_matrix: Matrix3F,
    measurement_vector: Vector3dF,
    measurement_noise_variance: f64,
    iteration_count: u32,
}

impl Default for KalmanFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl KalmanFilter {
    /// Creates a filter with no observations.
    pub fn new() -> Self {
        KalmanFilter {
            state_estimation: Vector3dF::default(),
            error_covariance_matrix: Matrix3F::identity(),
            state_transition_matrix: get_state_transition(1.0),
            measurement_vector: Vector3dF::new(1.0, 0.0, 0.0),
            measurement_noise_variance: SIGMA_MEASUREMENT,
            iteration_count: 0,
        }
    }

    /// Returns the estimated state: position, velocity and acceleration.
    pub fn get_state_estimation(&self) -> &Vector3dF {
        &self.state_estimation
    }

    /// Returns true after enough observations.
    pub fn stable(&self) -> bool {
        self.iteration_count >= STABLE_ITER_NUM
    }

    /// Adds an observation taken `dt` seconds after the previous one.
    pub fn update(&mut self, observation: f64, dt: f64) {
        let first = self.iteration_count == 0;
        self.iteration_count = self.iteration_count.wrapping_add(1);
        if first {
            self.state_estimation = Vector3dF::new(observation as f32, 0.0, 0.0);
            return;
        }
        self.predict(dt);
        let y = observation
            - f64::from(dot_product(
                &self.measurement_vector,
                &self.state_estimation,
            ));
        let s = f64::from(dot_product(
            &self.measurement_vector,
            &matrix_product_vector(&self.error_covariance_matrix, &self.measurement_vector),
        )) + self.measurement_noise_variance;
        let kalman_gain = scale_vector3d_uniform(
            &matrix_product_vector(&self.error_covariance_matrix, &self.measurement_vector),
            (1.0 / s) as f32,
        );
        let correction = scale_vector3d_uniform(&kalman_gain, y as f32);
        self.state_estimation += correction;
        let i_kh = Matrix3F::identity().sub(&Matrix3F::from_outer_product(
            &kalman_gain,
            &self.measurement_vector,
        ));
        self.error_covariance_matrix = matrix_product(
            &matrix_product(&i_kh, &self.error_covariance_matrix),
            &i_kh.transpose(),
        )
        .add(&Matrix3F::from_outer_product(
            &scale_vector3d_uniform(&kalman_gain, self.measurement_noise_variance as f32),
            &kalman_gain,
        ));
    }

    /// Forgets all observations.
    pub fn reset(&mut self) {
        self.state_estimation = Vector3dF::default();
        self.error_covariance_matrix = Matrix3F::identity();
        self.iteration_count = 0;
    }

    /// Returns the estimated position.
    pub fn get_position(&self) -> f64 {
        f64::from(self.get_state_estimation().x())
    }

    /// Returns the estimated velocity.
    pub fn get_velocity(&self) -> f64 {
        f64::from(self.get_state_estimation().y())
    }

    /// Returns the estimated acceleration.
    pub fn get_acceleration(&self) -> f64 {
        f64::from(self.get_state_estimation().z())
    }

    /// Advances the state and its covariance by `dt` seconds.
    ///
    /// # Panics
    ///
    /// Panics if there has been no observation yet.
    fn predict(&mut self, dt: f64) {
        assert!(self.iteration_count > 0, "CHECK_GT(iteration_count_, 0)");
        self.state_transition_matrix = get_state_transition(dt);
        self.state_estimation =
            matrix_product_vector(&self.state_transition_matrix, &self.state_estimation);
        self.error_covariance_matrix = matrix_product(
            &matrix_product(&self.state_transition_matrix, &self.error_covariance_matrix),
            &self.state_transition_matrix.transpose(),
        )
        .add(&get_process_noise(dt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-2
    }

    #[test]
    fn new_filter_is_empty_and_not_stable() {
        let filter = KalmanFilter::new();
        assert_eq!(filter.get_state_estimation(), &Vector3dF::default());
        assert!(!filter.stable());
        assert_eq!(filter.get_position(), 0.0);
        assert_eq!(filter.get_velocity(), 0.0);
        assert_eq!(filter.get_acceleration(), 0.0);
    }

    #[test]
    fn first_update_sets_position_only() {
        let mut filter = KalmanFilter::new();
        filter.update(5.0, 0.01);
        assert_eq!(
            filter.get_state_estimation(),
            &Vector3dF::new(5.0, 0.0, 0.0)
        );
        assert!(!filter.stable());
    }

    #[test]
    fn stable_after_four_updates() {
        let mut filter = KalmanFilter::new();
        for i in 0..3 {
            filter.update(f64::from(i), 0.01);
            assert!(!filter.stable());
        }
        filter.update(3.0, 0.01);
        assert!(filter.stable());
    }

    #[test]
    fn constant_signal_converges() {
        let mut filter = KalmanFilter::new();
        for _ in 0..50 {
            filter.update(10.0, 0.016);
        }
        assert!(close(filter.get_position(), 10.0));
        assert!(close(filter.get_velocity(), 0.0));
    }

    #[test]
    fn linear_signal_has_velocity() {
        let mut filter = KalmanFilter::new();
        for i in 0..100 {
            let t = f64::from(i) * 0.1;
            filter.update(2.0 * t, 0.1);
        }
        assert!(close(filter.get_position(), 2.0 * 99.0 * 0.1));
        assert!(close(filter.get_velocity(), 2.0));
    }

    #[test]
    fn reset_forgets_observations() {
        let mut filter = KalmanFilter::new();
        for _ in 0..5 {
            filter.update(7.0, 0.01);
        }
        assert!(filter.stable());
        filter.reset();
        assert!(!filter.stable());
        assert_eq!(filter.get_state_estimation(), &Vector3dF::default());
        filter.update(1.0, 0.01);
        assert_eq!(
            filter.get_state_estimation(),
            &Vector3dF::new(1.0, 0.0, 0.0)
        );
    }

    #[test]
    fn state_transition_matches_the_model() {
        let m = get_state_transition(0.5);
        assert_eq!(m.data, [1.0, 0.5, 0.125, 0.0, 1.0, 0.5, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn process_noise_matches_the_model() {
        let noise = get_process_noise(1.0);
        // process_noise = (0.5, 1, 1); covariance = outer(p, 0.01 * p).
        let expected = [
            0.5 * 0.005,
            0.5 * 0.01,
            0.5 * 0.01,
            1.0 * 0.005,
            1.0 * 0.01,
            1.0 * 0.01,
            1.0 * 0.005,
            1.0 * 0.01,
            1.0 * 0.01,
        ];
        for (actual, want) in noise.data.iter().zip(expected.iter()) {
            assert!((f64::from(*actual) - want).abs() < 1e-7);
        }
    }
}
