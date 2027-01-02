// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/svg/animation/smil_repeat_count.h`.
//!
//! `SMILRepeatCount` is the value of the `repeatCount` SMIL attribute. It is a
//! single `f64`: NaN is unspecified, positive infinity is indefinite, negative
//! infinity is invalid, and any other value is a finite number.

/// `SMILRepeatCount`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmilRepeatCount {
    value: f64,
}

impl SmilRepeatCount {
    /// `SMILRepeatCount::Unspecified()`: the attribute is not specified.
    pub fn unspecified() -> Self {
        Self::new(f64::NAN)
    }

    /// `SMILRepeatCount::Indefinite()`.
    pub fn indefinite() -> Self {
        Self::new(f64::INFINITY)
    }

    /// `SMILRepeatCount::Numeric(double)`. The value must be finite and above
    /// zero (`DCHECK`, so checked in debug builds only).
    pub fn numeric(value: f64) -> Self {
        debug_assert!(value.is_finite());
        debug_assert!(value > 0.0);
        Self::new(value)
    }

    /// `SMILRepeatCount::Invalid()`: the attribute may have changed and needs to
    /// be parsed again.
    pub fn invalid() -> Self {
        Self::new(f64::NEG_INFINITY)
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.value != f64::NEG_INFINITY
    }

    /// `IsUnspecified()`. Requires a valid value (`DCHECK`).
    pub fn is_unspecified(&self) -> bool {
        debug_assert!(self.is_valid());
        self.value.is_nan()
    }

    /// `IsIndefinite()`. Requires a valid value (`DCHECK`).
    pub fn is_indefinite(&self) -> bool {
        debug_assert!(self.is_valid());
        self.value.is_infinite()
    }

    /// `NumericValue()`. Requires a valid, finite value (`DCHECK`).
    pub fn numeric_value(&self) -> f64 {
        debug_assert!(!self.is_unspecified());
        debug_assert!(!self.is_indefinite());
        debug_assert!(self.is_valid());
        self.value
    }

    fn new(value: f64) -> Self {
        Self { value }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unspecified_is_valid_nan() {
        let count = SmilRepeatCount::unspecified();
        assert!(count.is_valid());
        assert!(count.is_unspecified());
        assert!(!count.is_indefinite());
    }

    #[test]
    fn indefinite_is_valid_infinity() {
        let count = SmilRepeatCount::indefinite();
        assert!(count.is_valid());
        assert!(count.is_indefinite());
        assert!(!count.is_unspecified());
    }

    #[test]
    fn numeric_keeps_its_value() {
        let count = SmilRepeatCount::numeric(2.5);
        assert!(count.is_valid());
        assert!(!count.is_unspecified());
        assert!(!count.is_indefinite());
        assert_eq!(count.numeric_value(), 2.5);
    }

    #[test]
    fn invalid_is_not_valid() {
        let count = SmilRepeatCount::invalid();
        assert!(!count.is_valid());
    }
}
