// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `Result<SuccessType, ErrorType>`: the success or failure of an operation,
//! with the success value or the error details. Ports `remoting/base/result.h`.
//!
//! The C++ class has constructors that take a tag (`kSuccessTag`, `kErrorTag`),
//! copy and move operations that are chosen by the types, and implicit
//! conversions. In Rust these are `from_success`, `from_error`, `Clone`, moves
//! and `convert`.

/// `Result<S, E>`. It holds exactly one of a success value `S` and an error
/// `E`.
#[derive(Clone, Debug)]
pub struct Result<S, E> {
    inner: std::result::Result<S, E>,
}

impl<S, E> Result<S, E> {
    /// Constructs a result in the success state. `Result(kSuccessTag, value)`.
    pub fn from_success(value: S) -> Self {
        Self { inner: Ok(value) }
    }

    /// Constructs a result in the error state. `Result(kErrorTag, error)`.
    pub fn from_error(error: E) -> Self {
        Self { inner: Err(error) }
    }

    /// Destroys the current value and stores a new success value. Returns the
    /// stored value. `EmplaceSuccess`.
    pub fn emplace_success(&mut self, value: S) -> &mut S {
        self.inner = Ok(value);
        match &mut self.inner {
            Ok(success) => success,
            Err(_) => unreachable_state(),
        }
    }

    /// Destroys the current value and stores a new error value. Returns the
    /// stored error. `EmplaceError`.
    pub fn emplace_error(&mut self, error: E) -> &mut E {
        self.inner = Err(error);
        match &mut self.inner {
            Err(error) => error,
            Ok(_) => unreachable_state(),
        }
    }

    /// Maps the success value with `on_success`. An error passes through
    /// unchanged and `on_success` is not called. `Map` on an rvalue.
    pub fn map<S2>(self, on_success: impl FnOnce(S) -> S2) -> Result<S2, E> {
        match self.inner {
            Ok(value) => Result::from_success(on_success(value)),
            Err(error) => Result::from_error(error),
        }
    }

    /// Maps the success value with `on_success`, which takes a reference. `Map`
    /// on an lvalue. The error is copied when there is one.
    pub fn map_ref<'a, S2>(&'a self, on_success: impl FnOnce(&'a S) -> S2) -> Result<S2, E>
    where
        E: Clone,
    {
        match &self.inner {
            Ok(value) => Result::from_success(on_success(value)),
            Err(error) => Result::from_error(error.clone()),
        }
    }

    /// Maps the error value with `on_error`. A success passes through unchanged
    /// and `on_error` is not called. `MapError` on an rvalue.
    pub fn map_error<E2>(self, on_error: impl FnOnce(E) -> E2) -> Result<S, E2> {
        match self.inner {
            Ok(value) => Result::from_success(value),
            Err(error) => Result::from_error(on_error(error)),
        }
    }

    /// Maps the error value with `on_error`, which takes a reference. `MapError`
    /// on an lvalue. The success value is copied when there is one.
    pub fn map_error_ref<'a, E2>(&'a self, on_error: impl FnOnce(&'a E) -> E2) -> Result<S, E2>
    where
        S: Clone,
    {
        match &self.inner {
            Ok(value) => Result::from_success(value.clone()),
            Err(error) => Result::from_error(on_error(error)),
        }
    }

    /// Calls `on_success`, which returns a result, with the success value. The
    /// returned result is the result of `on_success`, with its error converted
    /// to `E`. An error passes through unchanged. `AndThen` on an rvalue.
    pub fn and_then<S2, E2>(self, on_success: impl FnOnce(S) -> Result<S2, E2>) -> Result<S2, E>
    where
        E2: Into<E>,
    {
        match self.inner {
            Ok(value) => on_success(value).convert_error(),
            Err(error) => Result::from_error(error),
        }
    }

    /// `AndThen` on an lvalue. The success value is passed as a reference, and
    /// the error is copied when there is one.
    pub fn and_then_ref<'a, S2, E2>(
        &'a self,
        on_success: impl FnOnce(&'a S) -> Result<S2, E2>,
    ) -> Result<S2, E>
    where
        E: Clone,
        E2: Into<E>,
    {
        match &self.inner {
            Ok(value) => on_success(value).convert_error(),
            Err(error) => Result::from_error(error.clone()),
        }
    }

    /// Calls `on_error`, which returns a result, with the error value. The
    /// returned result is the result of `on_error`, with its success converted
    /// to `S`. A success passes through unchanged. `OrElse` on an rvalue.
    pub fn or_else<S2, E2>(self, on_error: impl FnOnce(E) -> Result<S2, E2>) -> Result<S, E2>
    where
        S2: Into<S>,
    {
        match self.inner {
            Ok(value) => Result::from_success(value),
            Err(error) => on_error(error).convert_success(),
        }
    }

    /// `OrElse` on an lvalue. The error is passed as a reference, and the
    /// success value is copied when there is one.
    pub fn or_else_ref<'a, S2, E2>(
        &'a self,
        on_error: impl FnOnce(&'a E) -> Result<S2, E2>,
    ) -> Result<S, E2>
    where
        S: Clone,
        S2: Into<S>,
    {
        match &self.inner {
            Ok(value) => Result::from_success(value.clone()),
            Err(error) => on_error(error).convert_success(),
        }
    }

    /// Calls `on_success` or `on_error` depending on the state, with the value
    /// of that state. `Visit` on an rvalue.
    pub fn visit<R>(self, on_success: impl FnOnce(S) -> R, on_error: impl FnOnce(E) -> R) -> R {
        match self.inner {
            Ok(value) => on_success(value),
            Err(error) => on_error(error),
        }
    }

    /// `Visit` on an lvalue: the visitors get references.
    pub fn visit_ref<'a, R>(
        &'a self,
        on_success: impl FnOnce(&'a S) -> R,
        on_error: impl FnOnce(&'a E) -> R,
    ) -> R {
        match &self.inner {
            Ok(value) => on_success(value),
            Err(error) => on_error(error),
        }
    }

    /// `Visit` on a mutable lvalue: the visitors get mutable references.
    pub fn visit_mut<R>(
        &mut self,
        on_success: impl FnOnce(&mut S) -> R,
        on_error: impl FnOnce(&mut E) -> R,
    ) -> R {
        match &mut self.inner {
            Ok(value) => on_success(value),
            Err(error) => on_error(error),
        }
    }

    /// Returns true if the result holds a success value. `is_success`.
    pub fn is_success(&self) -> bool {
        self.inner.is_ok()
    }

    /// Returns true if the result holds an error. `is_error`.
    pub fn is_error(&self) -> bool {
        self.inner.is_err()
    }

    /// The success value.
    ///
    /// # Panics
    ///
    /// Panics if the result is an error.
    pub fn success(&self) -> &S {
        match &self.inner {
            Ok(value) => value,
            Err(_) => panic!("Result::success() called on an error result"),
        }
    }

    /// The success value, mutably.
    ///
    /// # Panics
    ///
    /// Panics if the result is an error.
    pub fn success_mut(&mut self) -> &mut S {
        match &mut self.inner {
            Ok(value) => value,
            Err(_) => panic!("Result::success_mut() called on an error result"),
        }
    }

    /// The error value.
    ///
    /// # Panics
    ///
    /// Panics if the result is a success.
    pub fn error(&self) -> &E {
        match &self.inner {
            Err(error) => error,
            Ok(_) => panic!("Result::error() called on a success result"),
        }
    }

    /// The error value, mutably.
    ///
    /// # Panics
    ///
    /// Panics if the result is a success.
    pub fn error_mut(&mut self) -> &mut E {
        match &mut self.inner {
            Err(error) => error,
            Ok(_) => panic!("Result::error_mut() called on a success result"),
        }
    }

    /// Converts the success and error types with `Into`. `convert` is the
    /// implicit conversion between two `Result` types of C++.
    pub fn convert<S2, E2>(self) -> Result<S2, E2>
    where
        S: Into<S2>,
        E: Into<E2>,
    {
        match self.inner {
            Ok(value) => Result::from_success(value.into()),
            Err(error) => Result::from_error(error.into()),
        }
    }
}

impl<S, E2> Result<S, E2> {
    /// Converts the error type with `Into`. Used by `and_then`, where the
    /// returned result's error is converted to the error type of the caller.
    fn convert_error<E>(self) -> Result<S, E>
    where
        E2: Into<E>,
    {
        match self.inner {
            Ok(value) => Result::from_success(value),
            Err(error) => Result::from_error(error.into()),
        }
    }

    /// Converts the success type with `Into`. Used by `or_else`, where the
    /// returned result's success is converted to the success type of the caller.
    fn convert_success<S2>(self) -> Result<S2, E2>
    where
        S: Into<S2>,
    {
        match self.inner {
            Ok(value) => Result::from_success(value.into()),
            Err(error) => Result::from_error(error),
        }
    }
}

/// `operator*` and `operator->` of the C++ class. They give the success value, and
/// panic on an error, as [`Result::success`] does.
impl<S, E> std::ops::Deref for Result<S, E> {
    type Target = S;

    /// # Panics
    ///
    /// Panics if the result is an error.
    fn deref(&self) -> &S {
        self.success()
    }
}

impl<S, E> std::ops::DerefMut for Result<S, E> {
    /// # Panics
    ///
    /// Panics if the result is an error.
    fn deref_mut(&mut self) -> &mut S {
        self.success_mut()
    }
}

impl<S: Default, E> Default for Result<S, E> {
    /// Default constructs the success value. `Result()`.
    fn default() -> Self {
        Self::from_success(S::default())
    }
}

fn unreachable_state<T>() -> T {
    unreachable!("the state of a Result is always success or error")
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::Result;

    #[test]
    fn default_construction() {
        struct DefaultConstruct {
            value: String,
        }
        impl Default for DefaultConstruct {
            fn default() -> Self {
                Self {
                    value: "value1".to_string(),
                }
            }
        }
        let result: Result<DefaultConstruct, i32> = Result::default();
        assert!(result.is_success());
        assert_eq!(result.success().value, "value1");
    }

    // The C++ test has static_asserts that a Result is not default constructible
    // if its success type is not, and that copy and move are missing for
    // move-only types. Rust checks these through the trait bounds of the impls
    // (`Default`, `Clone`), so the compiler rejects such uses. The positive form
    // is checked here.
    #[test]
    fn default_needs_default_success_type() {
        fn assert_default<T: Default>() {}
        assert_default::<Result<String, i32>>();
    }

    #[test]
    fn tagged_success_construction() {
        let result: Result<String, i32> = Result::from_success("a".repeat(5));
        assert!(result.is_success());
        assert!(!result.is_error());
        assert_eq!(result.success(), "aaaaa");
    }

    #[test]
    fn tagged_error_construction() {
        let result: Result<String, i32> = Result::from_error(2);
        assert!(!result.is_success());
        assert!(result.is_error());
        assert_eq!(*result.error(), 2);
    }

    #[test]
    fn implicit_success_construction() {
        let result: Result<String, i32> = Result::from_success("value3".to_string());
        assert!(result.is_success());
        assert_eq!(result.success(), "value3");
    }

    #[test]
    fn implicit_error_construction() {
        let result: Result<String, i32> = Result::from_error(3);
        assert!(result.is_error());
        assert_eq!(*result.error(), 3);
    }

    #[test]
    fn success_copy_construction() {
        let result1: Result<String, i32> = Result::from_success("value4".to_string());
        let result2 = result1.clone();
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value4");
        // Ensure result1 wasn't modified.
        assert_eq!(result1.success(), "value4");
    }

    #[test]
    fn error_copy_construction() {
        let result1: Result<i32, String> = Result::from_error("value5".to_string());
        let result2 = result1.clone();
        assert!(result2.is_error());
        assert_eq!(result2.error(), "value5");
        // Ensure result1 wasn't modified.
        assert_eq!(result1.error(), "value5");
    }

    // C++ checks that the moved-from object is still a success with a null
    // unique_ptr. A moved-from Rust value cannot be used, so the test checks
    // the moved-to value only; the moved-from state does not exist in Rust.
    #[test]
    fn success_move_construction() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value6".to_string()));
        let result2 = result1;
        assert!(result2.is_success());
        assert_eq!(**result2.success(), "value6");
    }

    #[test]
    fn error_move_construction() {
        let result1: Result<i32, Box<String>> = Result::from_error(Box::new("value7".to_string()));
        let result2 = result1;
        assert!(result2.is_error());
        assert_eq!(**result2.error(), "value7");
    }

    #[test]
    fn success_copy_conversion() {
        let value = "value8";
        let result1: Result<&str, i32> = Result::from_success(value);
        let result2: Result<String, i32> = result1.clone().convert();
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value8");
        assert_eq!(*result1.success(), value);
    }

    #[test]
    fn error_copy_conversion() {
        let value = "value9";
        let result1: Result<i32, &str> = Result::from_error(value);
        let result2: Result<i32, String> = result1.clone().convert();
        assert!(result2.is_error());
        assert_eq!(result2.error(), "value9");
        assert_eq!(*result1.error(), value);
    }

    #[test]
    fn success_move_conversion() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value10".to_string()));
        let result2: Result<Rc<String>, i32> = result1.convert();
        assert!(result2.is_success());
        assert_eq!(result2.success().as_str(), "value10");
    }

    #[test]
    fn error_move_conversion() {
        let result1: Result<i32, Box<String>> = Result::from_error(Box::new("value11".to_string()));
        let result2: Result<i32, Rc<String>> = result1.convert();
        assert!(result2.is_error());
        assert_eq!(result2.error().as_str(), "value11");
    }

    #[test]
    fn destruction() {
        struct DestructIncrement<'a> {
            counter: &'a Cell<i32>,
        }
        impl Drop for DestructIncrement<'_> {
            fn drop(&mut self) {
                self.counter.set(self.counter.get() + 1);
            }
        }
        let success_count = Cell::new(0);
        let error_count = Cell::new(0);
        drop(Result::<DestructIncrement<'_>, i32>::from_success(
            DestructIncrement {
                counter: &success_count,
            },
        ));
        assert_eq!(success_count.get(), 1);
        assert_eq!(error_count.get(), 0);
        drop(Result::<i32, DestructIncrement<'_>>::from_error(
            DestructIncrement {
                counter: &error_count,
            },
        ));
        assert_eq!(success_count.get(), 1);
        assert_eq!(error_count.get(), 1);
    }

    #[test]
    fn copy_assignment() {
        let result1: Result<String, i32> = Result::from_success("value12".to_string());
        let mut result2: Result<String, i32> = Result::from_error(0);
        assert!(result2.is_error());
        result2 = result1.clone();
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value12");
    }

    #[test]
    fn move_assignment() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value13".to_string()));
        let mut result2: Result<Box<String>, i32> = Result::from_error(0);
        assert!(result2.is_error());
        result2 = result1;
        assert!(result2.is_success());
        assert_eq!(**result2.success(), "value13");
    }

    #[test]
    fn copy_conversion_assignment() {
        let value1 = "value14";
        let result1: Result<&str, i32> = Result::from_success(value1);
        let mut result2: Result<String, i32> = Result::from_error(0);
        assert!(result2.is_error());
        result2 = result1.convert();
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value14");
    }

    #[test]
    fn move_conversion_assignment() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value15".to_string()));
        let mut result2: Result<Rc<String>, i32> = Result::from_error(0);
        assert!(result2.is_error());
        result2 = result1.convert();
        assert!(result2.is_success());
        assert_eq!(result2.success().as_str(), "value15");
    }

    #[test]
    fn emplace_success() {
        let mut result: Result<String, i32> = Result::from_error(0);
        result.emplace_success("ppppp".to_string());
        assert!(result.is_success());
        assert_eq!(result.success(), "ppppp");
    }

    #[test]
    fn emplace_error() {
        let mut result: Result<String, i32> = Result::default();
        result.emplace_error(17);
        assert!(result.is_error());
        assert_eq!(*result.error(), 17);
    }

    #[test]
    fn map_lvalue() {
        let result1: Result<String, i32> = Result::from_success("value18".to_string());
        let result2: Result<&str, i32> = result1.map_ref(|value| value.as_str());
        assert!(result2.is_success());
        assert_eq!(*result2.success(), "value18");
    }

    #[test]
    fn map_rvalue() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value19".to_string()));
        let result2: Result<String, i32> = result1.map(|value| *value);
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value19");
    }

    #[test]
    fn map_passes_error_through() {
        let result1: Result<String, i32> = Result::from_error(20);
        let result2: Result<&str, i32> = result1.map_ref(|value| value.as_str());
        assert!(result2.is_error());
        assert_eq!(*result2.error(), 20);
    }

    #[test]
    fn map_error_lvalue() {
        let result1: Result<String, i32> = Result::from_error(21);
        let result2: Result<String, i32> = result1.map_error_ref(|value| value + 1);
        assert!(result2.is_error());
        assert_eq!(*result2.error(), 22);
    }

    #[test]
    fn map_error_rvalue() {
        let result1: Result<i32, Box<String>> = Result::from_error(Box::new("value23".to_string()));
        let result2: Result<i32, Box<usize>> = result1.map_error(|value| Box::new(value.len()));
        assert!(result2.is_error());
        assert_eq!(**result2.error(), 7);
    }

    #[test]
    fn map_error_passes_success_through() {
        let result1: Result<String, i32> = Result::from_success("value24".to_string());
        let result2: Result<String, f32> = result1.map_error(|value| value as f32 * 2.0);
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value24");
    }

    #[test]
    fn and_then_lvalue() {
        let result1: Result<String, i32> = Result::from_success("value25".to_string());
        // The error converts from i16 to i32. C++ converts the error from float,
        // which Rust does not do implicitly.
        let result2: Result<&str, i32> =
            result1.and_then_ref(|_| Result::<&str, i16>::from_error(26));
        assert!(result2.is_error());
        assert_eq!(*result2.error(), 26);
    }

    #[test]
    fn and_then_rvalue() {
        let result1: Result<Box<String>, i32> =
            Result::from_success(Box::new("value27".to_string()));
        let result2: Result<String, i32> =
            result1.and_then(|value| Result::<String, i32>::from_success(*value));
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value27");
    }

    #[test]
    fn and_then_passes_error_through() {
        let result1: Result<String, i32> = Result::from_error(28);
        let result2: Result<i32, i32> =
            result1.and_then_ref(|_| Result::<i32, i32>::from_success(29));
        assert!(result2.is_error());
        assert_eq!(*result2.error(), 28);
    }

    #[test]
    fn or_else_lvalue() {
        let result1: Result<String, i32> = Result::from_error(30);
        let result2: Result<String, i32> =
            result1.or_else_ref(|_| Result::from_success("value31".to_string()));
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value31");
    }

    #[test]
    fn or_else_rvalue() {
        let result1: Result<i32, Box<String>> = Result::from_error(Box::new("value32".to_string()));
        let result2: Result<i32, String> =
            result1.or_else(|_| Result::<i32, String>::from_error("value33".to_string()));
        assert!(result2.is_error());
        assert_eq!(result2.error(), "value33");
    }

    #[test]
    fn or_else_passes_success_through() {
        let result1: Result<String, i32> = Result::from_success("value34".to_string());
        let result2: Result<String, f32> =
            result1.or_else(|value| Result::<String, f32>::from_error(value as f32 * 2.0));
        assert!(result2.is_success());
        assert_eq!(result2.success(), "value34");
    }

    #[test]
    fn visit() {
        // The C++ test has one visitor with overloads for const, lvalue and
        // rvalue arguments. Each overload is one visit call here.
        let mut result: Result<String, String> = Result::default();
        result.emplace_success("value35".to_string());
        let success1: char = result.visit_ref(
            |value| {
                assert_eq!(value, "value35");
                '\u{1}'
            },
            |value| {
                assert_eq!(value, "value36");
                '\0'
            },
        );
        assert_eq!(success1, '\u{1}');
        let success2: bool = result.visit_mut(
            |value| {
                assert_eq!(value, "value35");
                true
            },
            |_| false,
        );
        assert!(success2);
        let success3: i32 = result.clone().visit(
            |value| {
                assert_eq!(value, "value35");
                1
            },
            |_| 0,
        );
        assert_eq!(success3, 1);

        result.emplace_error("value36".to_string());
        let error1: char = result.visit_ref(
            |_| '\u{1}',
            |value| {
                assert_eq!(value, "value36");
                '\0'
            },
        );
        assert_eq!(error1, '\0');
        let error2: bool = result.visit_mut(
            |_| true,
            |value| {
                assert_eq!(value, "value36");
                false
            },
        );
        assert!(!error2);
        let error3: i32 = result.visit(
            |_| 1,
            |value| {
                assert_eq!(value, "value36");
                0
            },
        );
        assert_eq!(error3, 0);
    }
}
