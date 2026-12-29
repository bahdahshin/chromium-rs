// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/error_state.h` and `.cc`.
//!
//! The `ERRORSTATE_*` macros of the header are [`set_gl_error!`],
//! [`set_gl_error_invalid_enum!`], [`set_gl_error_invalid_parami!`],
//! [`set_gl_error_invalid_paramf!`], [`copy_real_gl_errors_to_wrapper!`],
//! [`peek_gl_error!`] and [`clear_real_gl_errors!`]. They pass `file!()` and
//! `line!()`, as the C++ macros pass `__FILE__` and `__LINE__`.
//!
//! The GL driver, the logger and the `GLES2Util` helpers are not in a crate.
//! They are the traits [`GlErrorSource`], [`GlErrorLogger`] and [`Gles2Util`].

use std::cell::RefCell;

use gpu_command_buffer_s5::logger::Logger;

/// `GL_NO_ERROR`.
pub const GL_NO_ERROR: u32 = 0;
/// `GL_INVALID_ENUM`.
pub const GL_INVALID_ENUM: u32 = 0x0500;
/// `GL_OUT_OF_MEMORY`.
pub const GL_OUT_OF_MEMORY: u32 = 0x0505;
/// `GL_CONTEXT_LOST_KHR`.
pub const GL_CONTEXT_LOST_KHR: u32 = 0x0507;

/// `gpu::gles2::ErrorStateClient`.
pub trait ErrorStateClient {
    /// `OnContextLostError()`.
    fn on_context_lost_error(&self);

    /// `OnOutOfMemoryError()`. `GL_OUT_OF_MEMORY` can cause side effects such
    /// as losing the context.
    fn on_out_of_memory_error(&self);
}

/// The GL driver as the error state reads it: `glGetError` of the current
/// context.
pub trait GlErrorSource {
    /// `glGetError()` of the current context. Returns `None` if no driver or
    /// context is current, which the C++ checks with `g_current_gl_driver`.
    fn current_gl_get_error(&self) -> Option<u32>;
}

/// The `gpu::gles2::Logger` as the error state writes to it.
pub trait GlErrorLogger {
    /// `LogMessage(filename, line, message)`.
    fn log_message(&self, filename: &str, line: i32, message: &str);
}

impl GlErrorLogger for RefCell<Logger<'_>> {
    fn log_message(&self, filename: &str, line: i32, message: &str) {
        self.borrow_mut().log_message(filename, line, message);
    }
}

/// The `GLES2Util` helpers that the error state uses. They are in
/// `gpu/command_buffer/common/gles2_cmd_utils.h`, which no crate has.
pub trait Gles2Util {
    /// `GLES2Util::GLErrorBitToGLError(mask)`.
    fn gl_error_bit_to_gl_error(&self, mask: u32) -> u32;

    /// `GLES2Util::GLErrorToErrorBit(error)`.
    fn gl_error_to_error_bit(&self, error: u32) -> u32;

    /// `GLES2Util::GetStringEnum(value)`: the name of a GL enum.
    fn get_string_enum(&self, value: u32) -> String;
}

/// `gpu::gles2::ErrorState`: the GL errors that the decoder reports.
pub trait ErrorState {
    /// `GetGLError()`. Returns the next error, and clears it.
    fn get_gl_error(&mut self) -> u32;

    /// `SetGLError(filename, line, error, function_name, msg)`. The message is
    /// logged if it is `Some`.
    fn set_gl_error(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        msg: Option<&str>,
    );

    /// `SetGLErrorInvalidEnum(filename, line, function_name, value, label)`.
    fn set_gl_error_invalid_enum(
        &mut self,
        filename: &str,
        line: i32,
        function_name: &str,
        value: u32,
        label: &str,
    );

    /// `SetGLErrorInvalidParami(filename, line, error, function_name, pname,
    /// param)`.
    fn set_gl_error_invalid_parami(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        pname: u32,
        param: i32,
    );

    /// `SetGLErrorInvalidParamf(filename, line, error, function_name, pname,
    /// param)`.
    fn set_gl_error_invalid_paramf(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        pname: u32,
        param: f32,
    );

    /// `PeekGLError(filename, line, function_name)`. Looks at the real error
    /// and still passes it on.
    fn peek_gl_error(&mut self, filename: &str, line: i32, function_name: &str) -> u32;

    /// `CopyRealGLErrorsToWrapper(filename, line, function_name)`. Moves all
    /// the pending real errors to the wrapper.
    fn copy_real_gl_errors_to_wrapper(&mut self, filename: &str, line: i32, function_name: &str);

    /// `ClearRealGLErrors(filename, line, function_name)`.
    ///
    /// # Panics
    ///
    /// Panics if a real error other than `GL_CONTEXT_LOST_KHR` and
    /// `GL_OUT_OF_MEMORY` is pending, as the C++ `NOTREACHED()` does.
    fn clear_real_gl_errors(&mut self, filename: &str, line: i32, function_name: &str);
}

/// `ErrorStateImpl`: the error state of a decoder.
pub struct ErrorStateImpl<'a> {
    /// The last error message set.
    last_error: String,
    /// The current GL error bits.
    error_bits: u32,
    client: &'a dyn ErrorStateClient,
    logger: &'a dyn GlErrorLogger,
    driver: &'a dyn GlErrorSource,
    gles2: &'a dyn Gles2Util,
    check_real_gl_errors: bool,
}

/// `ErrorState::Create(client, logger, check_real_gl_errors)`.
pub fn create<'a>(
    client: &'a dyn ErrorStateClient,
    logger: &'a dyn GlErrorLogger,
    driver: &'a dyn GlErrorSource,
    gles2: &'a dyn Gles2Util,
    check_real_gl_errors: bool,
) -> ErrorStateImpl<'a> {
    ErrorStateImpl::new(client, logger, driver, gles2, check_real_gl_errors)
}

impl<'a> ErrorStateImpl<'a> {
    /// `ErrorStateImpl(client, logger, check_real_gl_errors)`.
    pub fn new(
        client: &'a dyn ErrorStateClient,
        logger: &'a dyn GlErrorLogger,
        driver: &'a dyn GlErrorSource,
        gles2: &'a dyn Gles2Util,
        check_real_gl_errors: bool,
    ) -> Self {
        Self {
            last_error: String::new(),
            error_bits: 0,
            client,
            logger,
            driver,
            gles2,
            check_real_gl_errors,
        }
    }

    /// The last error message that was set. The C++ keeps it, and no code
    /// reads it.
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    /// `GetRealGLError()`. Skips the query when real errors are not checked, or
    /// when no context is current, so that the errors of another context (such
    /// as WebGL's) are not drained.
    fn get_real_gl_error(&self) -> u32 {
        if self.check_real_gl_errors {
            if let Some(error) = self.driver.current_gl_get_error() {
                return error;
            }
        }
        GL_NO_ERROR
    }

    /// `GetErrorHandleContextLoss()`. A lost context is reported to the client,
    /// and is not returned as an error.
    fn get_error_handle_context_loss(&self) -> u32 {
        let error = self.get_real_gl_error();
        if error == GL_CONTEXT_LOST_KHR {
            self.client.on_context_lost_error();
            // The version of the robustness extension that introduces this error
            // is not exposed by the command buffer, so it is not returned.
            return GL_NO_ERROR;
        }
        error
    }
}

impl ErrorState for ErrorStateImpl<'_> {
    fn get_gl_error(&mut self) -> u32 {
        // Check the GL error first, then the wrapped error.
        let mut error = self.get_error_handle_context_loss();
        if error == GL_NO_ERROR && self.error_bits != 0 {
            let mut mask: u32 = 1;
            while mask != 0 {
                if self.error_bits & mask != 0 {
                    error = self.gles2.gl_error_bit_to_gl_error(mask);
                    break;
                }
                mask <<= 1;
            }
        }
        if error != GL_NO_ERROR {
            // There was an error, so the corresponding wrapped error is cleared.
            self.error_bits &= !self.gles2.gl_error_to_error_bit(error);
        }
        error
    }

    fn set_gl_error(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        msg: Option<&str>,
    ) {
        if let Some(msg) = msg {
            self.last_error = msg.to_string();
            let message = format!(
                "GL ERROR :{} : {}: {}",
                self.gles2.get_string_enum(error),
                function_name,
                msg
            );
            self.logger.log_message(filename, line, &message);
        }
        self.error_bits |= self.gles2.gl_error_to_error_bit(error);
        if error == GL_OUT_OF_MEMORY {
            self.client.on_out_of_memory_error();
        }
    }

    fn set_gl_error_invalid_enum(
        &mut self,
        filename: &str,
        line: i32,
        function_name: &str,
        value: u32,
        label: &str,
    ) {
        let msg = format!("{} was {}", label, self.gles2.get_string_enum(value));
        self.set_gl_error(filename, line, GL_INVALID_ENUM, function_name, Some(&msg));
    }

    fn set_gl_error_invalid_parami(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        pname: u32,
        param: i32,
    ) {
        // The C++ converts `param` to unsigned when it names the enum.
        let param_enum = self.gles2.get_string_enum(param as u32);
        if error == GL_INVALID_ENUM {
            let msg = format!(
                "trying to set {} to {}",
                self.gles2.get_string_enum(pname),
                param_enum
            );
            self.set_gl_error(filename, line, GL_INVALID_ENUM, function_name, Some(&msg));
        } else {
            let msg = format!(
                "trying to set {} to {}",
                self.gles2.get_string_enum(pname),
                param
            );
            self.set_gl_error(filename, line, error, function_name, Some(&msg));
        }
    }

    fn set_gl_error_invalid_paramf(
        &mut self,
        filename: &str,
        line: i32,
        error: u32,
        function_name: &str,
        pname: u32,
        param: f32,
    ) {
        let msg = format!(
            "trying to set {} to {}",
            self.gles2.get_string_enum(pname),
            format_g(f64::from(param))
        );
        self.set_gl_error(filename, line, error, function_name, Some(&msg));
    }

    fn peek_gl_error(&mut self, filename: &str, line: i32, function_name: &str) -> u32 {
        let error = self.get_error_handle_context_loss();
        if error != GL_NO_ERROR {
            self.set_gl_error(filename, line, error, function_name, Some(""));
        }
        error
    }

    fn copy_real_gl_errors_to_wrapper(&mut self, filename: &str, line: i32, function_name: &str) {
        loop {
            let error = self.get_error_handle_context_loss();
            if error == GL_NO_ERROR {
                break;
            }
            self.set_gl_error(
                filename,
                line,
                error,
                function_name,
                Some("<- error from previous GL command"),
            );
        }
    }

    fn clear_real_gl_errors(&mut self, filename: &str, line: i32, function_name: &str) {
        // Clears and logs all the current GL errors.
        loop {
            let error = self.get_real_gl_error();
            if error == GL_NO_ERROR {
                break;
            }
            if error != GL_CONTEXT_LOST_KHR && error != GL_OUT_OF_MEMORY {
                // GL_OUT_OF_MEMORY can legally happen on a lost device.
                let message = format!(
                    "GL ERROR :{} : {}: was unhandled",
                    self.gles2.get_string_enum(error),
                    function_name
                );
                self.logger.log_message(filename, line, &message);
                panic!("GL error {error} was unhandled.");
            }
        }
    }
}

/// `set_gl_error`: `ERRORSTATE_SET_GL_ERROR(error_state, error, function_name,
/// msg)`.
#[macro_export]
macro_rules! set_gl_error {
    ($error_state:expr, $error:expr, $function_name:expr, $msg:expr) => {
        $crate::error_state::ErrorState::set_gl_error(
            $error_state,
            file!(),
            line!() as i32,
            $error,
            $function_name,
            Some($msg),
        )
    };
}

/// `ERRORSTATE_SET_GL_ERROR_INVALID_ENUM(error_state, function_name, value,
/// label)`.
#[macro_export]
macro_rules! set_gl_error_invalid_enum {
    ($error_state:expr, $function_name:expr, $value:expr, $label:expr) => {
        $crate::error_state::ErrorState::set_gl_error_invalid_enum(
            $error_state,
            file!(),
            line!() as i32,
            $function_name,
            $value,
            $label,
        )
    };
}

/// `ERRORSTATE_SET_GL_ERROR_INVALID_PARAMI(error_state, error, function_name,
/// pname, param)`.
#[macro_export]
macro_rules! set_gl_error_invalid_parami {
    ($error_state:expr, $error:expr, $function_name:expr, $pname:expr, $param:expr) => {
        $crate::error_state::ErrorState::set_gl_error_invalid_parami(
            $error_state,
            file!(),
            line!() as i32,
            $error,
            $function_name,
            $pname,
            $param,
        )
    };
}

/// `ERRORSTATE_SET_GL_ERROR_INVALID_PARAMF(error_state, error, function_name,
/// pname, param)`.
#[macro_export]
macro_rules! set_gl_error_invalid_paramf {
    ($error_state:expr, $error:expr, $function_name:expr, $pname:expr, $param:expr) => {
        $crate::error_state::ErrorState::set_gl_error_invalid_paramf(
            $error_state,
            file!(),
            line!() as i32,
            $error,
            $function_name,
            $pname,
            $param,
        )
    };
}

/// `ERRORSTATE_COPY_REAL_GL_ERRORS_TO_WRAPPER(error_state, function_name)`.
#[macro_export]
macro_rules! copy_real_gl_errors_to_wrapper {
    ($error_state:expr, $function_name:expr) => {
        $crate::error_state::ErrorState::copy_real_gl_errors_to_wrapper(
            $error_state,
            file!(),
            line!() as i32,
            $function_name,
        )
    };
}

/// `ERRORSTATE_PEEK_GL_ERROR(error_state, function_name)`.
#[macro_export]
macro_rules! peek_gl_error {
    ($error_state:expr, $function_name:expr) => {
        $crate::error_state::ErrorState::peek_gl_error(
            $error_state,
            file!(),
            line!() as i32,
            $function_name,
        )
    };
}

/// `ERRORSTATE_CLEAR_REAL_GL_ERRORS(error_state, function_name)`.
#[macro_export]
macro_rules! clear_real_gl_errors {
    ($error_state:expr, $function_name:expr) => {
        $crate::error_state::ErrorState::clear_real_gl_errors(
            $error_state,
            file!(),
            line!() as i32,
            $function_name,
        )
    };
}

/// `base::StringPrintf("%G", value)`: C's `%G` with the default precision of 6.
/// Trailing zeros are removed, and the exponent is used when it is below -4 or
/// at least the precision.
fn format_g(value: f64) -> String {
    const PRECISION: i32 = 6;
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-NAN".to_string()
        } else {
            "NAN".to_string()
        };
    }
    if value.is_infinite() {
        return if value < 0.0 {
            "-INF".to_string()
        } else {
            "INF".to_string()
        };
    }
    // The exponent after rounding to the precision, as `%E` gives it.
    let scientific = format!("{:.*e}", (PRECISION - 1) as usize, value);
    let exponent: i32 = scientific
        .split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or(0);
    if !(-4..PRECISION).contains(&exponent) {
        let (mantissa, _) = scientific.split_once('e').unwrap_or((&scientific, ""));
        let mantissa = strip_trailing_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}E{sign}{:02}", exponent.abs())
    } else {
        let decimals = (PRECISION - 1 - exponent).max(0) as usize;
        strip_trailing_zeros(&format!("{value:.decimals$}"))
    }
}

/// Removes the zeros after the decimal point, and the point if nothing follows.
fn strip_trailing_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests;
