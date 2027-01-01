// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/orca/orca_library.{h,cc}`.
//!
//! The C++ class loads `libimedecoder.so` with `base::ScopedNativeLibrary` and
//! calls the functions that it exports. Safe Rust with std alone cannot load a
//! native library, so the loading is a trait: [`OrcaLibraryLoader`] loads a
//! library, and [`OrcaSharedLibrary`] looks up and calls its functions. The
//! caller supplies the loader. The class logic around it is ported as written.
//!
//! The mojo receiver is passed as its handle (`MojoHandle`, a `uint32_t` in C),
//! which the caller gets from the pipe.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::orca_entry::{OrcaBindServiceStatus, OrcaLogSeverity};

/// The library that `OrcaLibrary` loads by default.
pub const DEFAULT_ORCA_LIBRARY_NAME: &str = "libimedecoder.so";

/// The exported function that resets the service.
pub const RESET_SERVICE_FUNCTION: &str = "OrcaResetService";
/// The exported function that binds the service.
pub const BIND_SERVICE_V2_FUNCTION: &str = "OrcaBindServiceV2";

/// Receives the messages that the library logs: its `OrcaLogger`.
pub type OrcaLogCallback<'a> = &'a mut dyn FnMut(OrcaLogSeverity, &str);

/// A loaded shared library, with the functions that `OrcaLibrary` calls.
pub trait OrcaSharedLibrary {
    /// True when the library exports `name`
    /// (`ScopedNativeLibrary::GetFunctionPointer` is not null).
    fn has_function(&self, name: &str) -> bool;

    /// Calls `OrcaBindServiceV2` with `receiver_handle` and the logger.
    fn bind_service_v2(
        &self,
        receiver_handle: u32,
        log: OrcaLogCallback<'_>,
    ) -> OrcaBindServiceStatus;

    /// Calls `OrcaResetService`.
    fn reset_service(&self);
}

/// Loads a shared library from a path. The error string is what
/// `ScopedNativeLibrary::GetError()->ToString()` gives.
pub trait OrcaLibraryLoader {
    /// Loads the library at `path`.
    fn load(&self, path: &Path) -> Result<Box<dyn OrcaSharedLibrary>, String>;
}

/// The severity that `logging::LogSeverity` uses for an Orca severity.
pub type LogSeverity = chromeos_ash_s1::logging::LogSeverity;

/// `OrcaLibrary::LogSink`.
pub type LogSink = Box<dyn Fn(LogSeverity, &str)>;

/// `OrcaLibrary::BindErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindErrorCode {
    /// Any other error.
    Other = 0,
    /// The library could not be loaded.
    LoadFailed,
    /// A function that the library must export was not found.
    GetFunctionPointerFailed,
    /// `OrcaBindServiceV2` did not return `OK`.
    BindFailed,
}

/// `OrcaLibrary::BindError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindError {
    pub code: BindErrorCode,
    pub message: String,
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

/// `ConvertLogSeverity`.
fn convert_log_severity(severity: OrcaLogSeverity) -> LogSeverity {
    match severity {
        OrcaLogSeverity::Warning => LogSeverity::Warning,
        OrcaLogSeverity::Error => LogSeverity::Error,
    }
}

/// `OrcaLibrary`: binds the Orca service in a shared library.
pub struct OrcaLibrary<L: OrcaLibraryLoader> {
    library_path: PathBuf,
    log_sink: LogSink,
    loader: L,
    library: Option<Box<dyn OrcaSharedLibrary>>,
}

impl<L: OrcaLibraryLoader> OrcaLibrary<L> {
    /// Uses the default library path and the default log sink.
    pub fn new(loader: L) -> Self {
        Self::with_path(PathBuf::from(DEFAULT_ORCA_LIBRARY_NAME), loader)
    }

    /// Uses `library_path` and the default log sink.
    pub fn with_path(library_path: PathBuf, loader: L) -> Self {
        Self::with_log_sink(library_path, Box::new(default_log_sink), loader)
    }

    /// Uses `library_path` and `log_sink`.
    pub fn with_log_sink(library_path: PathBuf, log_sink: LogSink, loader: L) -> Self {
        Self {
            library_path,
            log_sink,
            loader,
            library: None,
        }
    }

    /// `BindReceiver`: loads the library anew and binds `receiver_handle` with
    /// its `OrcaBindServiceV2`. The previously loaded library is dropped first.
    pub fn bind_receiver(&mut self, receiver_handle: u32) -> Result<(), BindError> {
        self.library = None;
        let library = self
            .loader
            .load(&self.library_path)
            .map_err(|message| BindError {
                code: BindErrorCode::LoadFailed,
                message,
            })?;
        let library = self.library.insert(library);
        if !library.has_function(BIND_SERVICE_V2_FUNCTION) {
            return Err(BindError {
                code: BindErrorCode::GetFunctionPointerFailed,
                message: String::new(),
            });
        }
        let log_sink = &self.log_sink;
        let mut log = |severity: OrcaLogSeverity, message: &str| {
            log_sink(convert_log_severity(severity), message);
        };
        if library.bind_service_v2(receiver_handle, &mut log) != OrcaBindServiceStatus::Ok {
            return Err(BindError {
                code: BindErrorCode::BindFailed,
                message: String::new(),
            });
        }
        Ok(())
    }
}

impl<L: OrcaLibraryLoader> Drop for OrcaLibrary<L> {
    /// `~OrcaLibrary`: resets the service when the library was loaded and
    /// exports `OrcaResetService`.
    fn drop(&mut self) {
        if let Some(library) = &self.library {
            if library.has_function(RESET_SERVICE_FUNCTION) {
                library.reset_service();
            }
        }
    }
}

/// `DefaultLogSink`: warnings and errors go to the log.
fn default_log_sink(severity: LogSeverity, message: &str) {
    match severity {
        LogSeverity::Warning | LogSeverity::Error => {
            eprintln!("[{severity:?}] {message}");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// What the fake library does when it is bound.
    #[derive(Clone, Copy)]
    enum Behaviour {
        Good,
        BadBind,
        WrongExports,
    }

    /// Records the calls, in place of a real shared library.
    struct FakeLibrary {
        behaviour: Behaviour,
        resets: Rc<Cell<u32>>,
    }

    impl OrcaSharedLibrary for FakeLibrary {
        fn has_function(&self, name: &str) -> bool {
            match self.behaviour {
                Behaviour::WrongExports => name == RESET_SERVICE_FUNCTION,
                _ => true,
            }
        }

        fn bind_service_v2(
            &self,
            _receiver_handle: u32,
            log: OrcaLogCallback<'_>,
        ) -> OrcaBindServiceStatus {
            match self.behaviour {
                Behaviour::Good => {
                    log(OrcaLogSeverity::Warning, "Success");
                    OrcaBindServiceStatus::Ok
                }
                Behaviour::BadBind | Behaviour::WrongExports => OrcaBindServiceStatus::UnknownError,
            }
        }

        fn reset_service(&self) {
            self.resets.set(self.resets.get() + 1);
        }
    }

    /// Loads the fake library for paths that contain `good`, `bad_bind` or
    /// `wrong_exports`. Any other path fails to load.
    struct FakeLoader {
        resets: Rc<Cell<u32>>,
        paths: RefCell<Vec<PathBuf>>,
    }

    impl OrcaLibraryLoader for FakeLoader {
        fn load(&self, path: &Path) -> Result<Box<dyn OrcaSharedLibrary>, String> {
            self.paths.borrow_mut().push(path.to_path_buf());
            let name = path.to_string_lossy();
            let behaviour = if name.contains("wrong_exports") {
                Behaviour::WrongExports
            } else if name.contains("bad_bind") {
                Behaviour::BadBind
            } else if name.contains("good") {
                Behaviour::Good
            } else {
                return Err("file not found".to_string());
            };
            Ok(Box::new(FakeLibrary {
                behaviour,
                resets: self.resets.clone(),
            }))
        }
    }

    fn loader() -> FakeLoader {
        FakeLoader {
            resets: Rc::new(Cell::new(0)),
            paths: RefCell::new(Vec::new()),
        }
    }

    fn library_with_sink(
        path: &str,
        loader: FakeLoader,
    ) -> (OrcaLibrary<FakeLoader>, Rc<RefCell<Vec<String>>>) {
        let logs = Rc::new(RefCell::new(Vec::new()));
        let sink_logs = logs.clone();
        let sink: LogSink = Box::new(move |_severity, message| {
            sink_logs.borrow_mut().push(message.to_string());
        });
        (
            OrcaLibrary::with_log_sink(PathBuf::from(path), sink, loader),
            logs,
        )
    }

    #[test]
    fn bind_missing_shared_library_fails() {
        let (mut library, _) = library_with_sink("non_existent", loader());
        let error = library.bind_receiver(1).expect_err("error");
        assert_eq!(BindErrorCode::LoadFailed, error.code);
        assert_eq!("file not found", error.message);
    }

    #[test]
    fn bind_shared_library_with_wrong_exports_fails() {
        let (mut library, _) = library_with_sink("wrong_exports", loader());
        let error = library.bind_receiver(1).expect_err("error");
        assert_eq!(BindErrorCode::GetFunctionPointerFailed, error.code);
    }

    #[test]
    fn bind_shared_library_with_bind_error_fails() {
        let (mut library, _) = library_with_sink("bad_bind", loader());
        let error = library.bind_receiver(1).expect_err("error");
        assert_eq!(BindErrorCode::BindFailed, error.code);
    }

    #[test]
    fn bind_shared_library_succeeds_and_logs_through_the_sink() {
        let (mut library, logs) = library_with_sink("good", loader());
        assert_eq!(Ok(()), library.bind_receiver(7));
        assert_eq!(vec!["Success".to_string()], *logs.borrow());
    }

    #[test]
    fn dropping_resets_the_service_once_loaded() {
        let shared = loader();
        let resets = shared.resets.clone();
        let (mut library, _) = library_with_sink("good", shared);
        assert_eq!(Ok(()), library.bind_receiver(7));
        assert_eq!(0, resets.get());
        drop(library);
        assert_eq!(1, resets.get());
    }

    #[test]
    fn dropping_without_a_library_does_not_reset() {
        let shared = loader();
        let resets = shared.resets.clone();
        let (library, _) = library_with_sink("non_existent", shared);
        drop(library);
        assert_eq!(0, resets.get());
    }

    #[test]
    fn default_path_is_the_orca_library() {
        let mut library = OrcaLibrary::new(loader());
        let error = library.bind_receiver(1).expect_err("error");
        assert_eq!(BindErrorCode::LoadFailed, error.code);
        assert_eq!(
            PathBuf::from(DEFAULT_ORCA_LIBRARY_NAME),
            library.loader.paths.borrow()[0]
        );
    }
}
