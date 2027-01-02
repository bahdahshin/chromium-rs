// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/persistence/site_data/exponential_moving_average.{h,cc}`.
//!
//! The C++ computes with `float` and `double` in the places the C++ does, so
//! the results match it bit for bit: `1.0 - alpha` is a double in C++, and the
//! pieces of the prepend formula are floats.

/// An exponential moving average with a fixed sample weight `alpha`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExponentialMovingAverage {
    /// The sample weight, `0.0 < alpha < 1.0`.
    alpha: f32,
    /// The first datum.
    first_datum: f32,
    /// The current value of the moving average.
    value: f32,
    /// The number of datums added to this average.
    num_datums: usize,
}

impl ExponentialMovingAverage {
    /// Creates a new moving average with `alpha` as the sample weight factor.
    /// `0.0 < alpha < 1.0` is expected, as in the C++ `DCHECK`.
    pub fn new(alpha: f32) -> Self {
        debug_assert!(alpha > 0.0 && alpha < 1.0);
        Self {
            alpha,
            first_datum: 0.0,
            value: 0.0,
            num_datums: 0,
        }
    }

    /// Appends a datum to the moving average.
    pub fn append_datum(&mut self, datum: f32) {
        if self.num_datums == 0 {
            self.first_datum = datum;
            self.value = datum;
        } else {
            // `datum * alpha` is a float product, as in the C++. The rest of the
            // sum is in double, and the result is stored in a float.
            let alpha = f64::from(self.alpha);
            let scaled_datum = datum * self.alpha;
            self.value = (f64::from(self.value) * (1.0 - alpha) + f64::from(scaled_datum)) as f32;
        }
        self.num_datums += 1;
    }

    /// Prepends a datum to the moving average. This is generally only used once,
    /// to update the average with the average of the datums of a previous session.
    pub fn prepend_datum(&mut self, datum: f32) {
        if self.num_datums == 0 {
            self.first_datum = datum;
            self.value = datum;
        } else {
            // Back the previous first datum out of the value.
            let beta = (1.0 - f64::from(self.alpha)) as f32;
            let exponent = (self.num_datums - 1) as f64;
            let betan = (1.0 - f64::from(self.alpha)).powf(exponent) as f32;
            let first_datum_contrib = self.first_datum * betan;
            let other_datums_contrib = self.value - first_datum_contrib;
            self.first_datum = datum;
            self.value =
                datum * betan * beta + first_datum_contrib * self.alpha + other_datums_contrib;
        }
        self.num_datums += 1;
    }

    /// Sets the average to no datums, with a zero value.
    pub fn clear(&mut self) {
        self.first_datum = 0.0;
        self.value = 0.0;
        self.num_datums = 0;
    }

    /// The sample weight.
    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    /// The current value of the moving average.
    pub fn value(&self) -> f32 {
        self.value
    }

    /// The number of datums added to this average.
    pub fn num_datums(&self) -> usize {
        self.num_datums
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_datum() {
        let mut avg = ExponentialMovingAverage::new(0.5);
        assert_eq!(0.5, avg.alpha());
        assert_eq!(0, avg.num_datums());
        assert_eq!(0.0, avg.value());

        avg.append_datum(10.0);
        assert_eq!(1, avg.num_datums());
        assert_eq!(10.0, avg.value());

        avg.append_datum(5.0);
        assert_eq!(2, avg.num_datums());
        assert_eq!(7.5, avg.value());

        avg.append_datum(2.0);
        assert_eq!(3, avg.num_datums());
        assert_eq!(4.75, avg.value());
    }

    #[test]
    fn append_datum_rounds_the_scaled_datum_to_float() {
        // `datum * alpha_` is a float product in the C++, and only the sum is
        // computed in double. With these values, a double product gives
        // 36.641632080078125 instead.
        let mut avg = ExponentialMovingAverage::new(0.9);
        // The bit patterns of 55.28595733642578, 34.57004165649414 and
        // 36.64163589477539 as floats.
        avg.append_datum(f32::from_bits(0x425d_24d2));
        avg.append_datum(f32::from_bits(0x420a_47b9));
        assert_eq!(avg.value(), f32::from_bits(0x4212_9109));
    }

    #[test]
    fn prepend_datum() {
        let mut avg = ExponentialMovingAverage::new(0.5);
        assert_eq!(0, avg.num_datums());

        avg.prepend_datum(2.0);
        assert_eq!(1, avg.num_datums());
        assert_eq!(2.0, avg.value());

        avg.prepend_datum(5.0);
        assert_eq!(2, avg.num_datums());
        assert_eq!(3.5, avg.value());

        avg.prepend_datum(10.0);
        assert_eq!(3, avg.num_datums());
        assert_eq!(4.75, avg.value());
    }

    #[test]
    fn continue_from_previous_session() {
        let mut avg1 = ExponentialMovingAverage::new(0.75);
        avg1.append_datum(10.0);
        avg1.append_datum(5.0);
        avg1.append_datum(3.5);
        // Get the value of the moving average to this point.
        let start_avg = avg1.value();

        // Create a new moving average and add some samples to both.
        let mut avg2 = ExponentialMovingAverage::new(0.75);
        avg1.append_datum(9.25);
        avg2.append_datum(9.25);
        avg1.append_datum(3.33);
        avg2.append_datum(3.33);
        assert_ne!(avg1.value(), avg2.value());

        // Prepending the start value of the first average to the second one
        // brings them into line.
        avg2.prepend_datum(start_avg);
        assert_eq!(avg1.value(), avg2.value());
    }

    #[test]
    fn clear() {
        let mut avg = ExponentialMovingAverage::new(0.25);
        assert_eq!(0.25, avg.alpha());
        avg.append_datum(5.25);
        avg.append_datum(3.25);
        avg.prepend_datum(2.25);
        let old_value = avg.value();
        assert_ne!(0.0, old_value);
        assert_ne!(0, avg.num_datums());

        // Clear it, and make sure it's reset properly.
        avg.clear();
        assert_eq!(0.0, avg.value());
        assert_eq!(0, avg.num_datums());

        avg.append_datum(5.25);
        avg.append_datum(3.25);
        avg.prepend_datum(2.25);
        assert_eq!(old_value, avg.value());
    }
}
