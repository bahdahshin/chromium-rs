// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/value_validator.h`.

/// `gpu::ValueValidator<T>`: a list of the values that are valid. `is_valid`
/// returns true if a value is in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueValidator<T> {
    valid_values: Vec<T>,
}

impl<T> Default for ValueValidator<T> {
    /// `ValueValidator() = default`.
    fn default() -> Self {
        Self {
            valid_values: Vec::new(),
        }
    }
}

impl<T: PartialEq + Copy> ValueValidator<T> {
    /// `ValueValidator(base::span<const T> valid_values)`.
    pub fn new(valid_values: &[T]) -> Self {
        let mut validator = Self::default();
        validator.add_values(valid_values);
        validator
    }

    /// `AddValue(value)`: the value is added unless it is already valid.
    pub fn add_value(&mut self, value: T) {
        if !self.is_valid(value) {
            self.valid_values.push(value);
        }
    }

    /// `AddValues(valid_values)`, in order.
    pub fn add_values(&mut self, valid_values: &[T]) {
        for &value in valid_values {
            self.add_value(value);
        }
    }

    /// `RemoveValues(invalid_values)`: for each value, the first matching entry
    /// is removed, if there is one.
    pub fn remove_values(&mut self, invalid_values: &[T]) {
        for value in invalid_values {
            if let Some(index) = self.valid_values.iter().position(|v| v == value) {
                self.valid_values.remove(index);
                debug_assert!(!self.is_valid(*value));
            }
        }
    }

    /// `IsValid(value)`.
    pub fn is_valid(&self, value: T) -> bool {
        self.valid_values.contains(&value)
    }

    /// `GetValues()`: the valid values in the order they were added.
    pub fn get_values(&self) -> &[T] {
        &self.valid_values
    }
}

#[cfg(test)]
mod tests {
    use super::ValueValidator;

    #[test]
    fn empty_validator_accepts_nothing() {
        let validator = ValueValidator::<u32>::default();
        assert!(!validator.is_valid(0));
        assert!(validator.get_values().is_empty());
    }

    #[test]
    fn constructor_keeps_values_in_order_without_duplicates() {
        let validator = ValueValidator::new(&[3, 1, 3, 2, 1]);
        assert_eq!(validator.get_values(), &[3, 1, 2]);
        assert!(validator.is_valid(2));
        assert!(!validator.is_valid(4));
    }

    #[test]
    fn add_value_ignores_a_value_that_is_already_valid() {
        let mut validator = ValueValidator::new(&[7]);
        validator.add_value(7);
        validator.add_value(8);
        assert_eq!(validator.get_values(), &[7, 8]);
    }

    #[test]
    fn remove_values_removes_each_listed_value_once() {
        let mut validator = ValueValidator::new(&[1, 2, 3]);
        validator.remove_values(&[2, 9, 1]);
        assert_eq!(validator.get_values(), &[3]);
        assert!(!validator.is_valid(2));
        assert!(!validator.is_valid(1));
        assert!(validator.is_valid(3));
    }

    #[test]
    fn remove_then_add_puts_the_value_at_the_end() {
        let mut validator = ValueValidator::new(&[1, 2]);
        validator.remove_values(&[1]);
        validator.add_value(1);
        assert_eq!(validator.get_values(), &[2, 1]);
    }

    #[test]
    fn works_with_non_integer_types() {
        let validator = ValueValidator::new(&["GL_RGBA", "GL_RGB"]);
        assert!(validator.is_valid("GL_RGB"));
        assert!(!validator.is_valid("GL_BGRA"));
    }
}
