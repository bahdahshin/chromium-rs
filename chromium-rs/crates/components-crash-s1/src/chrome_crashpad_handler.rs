// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/core/app/chrome_crashpad_handler.cc`.
//!
//! The C++ `main` calls `CrashpadHandlerMain`, which is Crashpad's entry point
//! and not part of this port. The embedder passes that entry point in, and this
//! function calls it with the arguments.

/// Runs the Crashpad handler with `args` (the program name followed by the
/// arguments), and returns its exit code.
pub fn main(args: &[String], crashpad_handler_main: impl FnOnce(&[String]) -> i32) -> i32 {
    crashpad_handler_main(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_arguments_and_returns_exit_code() {
        let args = vec!["crashpad_handler".to_string(), "--database=/x".to_string()];
        let code = main(&args, |received| {
            assert_eq!(received, args.as_slice());
            7
        });
        assert_eq!(code, 7);
    }
}
