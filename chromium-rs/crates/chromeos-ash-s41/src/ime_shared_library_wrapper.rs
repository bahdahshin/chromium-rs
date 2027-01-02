// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/ime_shared_library_wrapper.h` and `.cc`.
//!
//! Loading the library needs `dlopen`, which is not in std, so it is the trait
//! [`NativeLibraryLoader`], which the caller supplies. Each symbol that the C++
//! looks up by name is a method of [`NativeLibrary`] that returns the typed
//! function pointer, or `None` where `dlsym` returns null. The names of the C
//! symbols are in the constants below.
//!
//! The process singleton `GetInstance` is a thread-local instance, created on
//! first use in each thread by [`ImeSharedLibraryWrapperImpl::get_instance`].

use std::path::{Path, PathBuf};

use chromeos_ash_s1::logging::{LogSeverity, ScopedLogMessage};

use crate::shared_lib_interfaces::{
    CSerializedProto, ChromeLoggerFunc, ImeClientDelegate, ImeCrosPlatform,
};

/// `kSetImeEngineLoggerFnName`.
pub const SET_IME_ENGINE_LOGGER_FN_NAME: &str = "SetImeEngineLogger";
/// `kInitProtoModeFnName`.
pub const INIT_PROTO_MODE_FN_NAME: &str = "InitProtoMode";
/// `kCloseProtoModeFnName`.
pub const CLOSE_PROTO_MODE_FN_NAME: &str = "CloseProtoMode";
/// `kImeDecoderSupportsFnName`.
pub const IME_DECODER_SUPPORTS_FN_NAME: &str = "ImeDecoderSupports";
/// `kImeDecoderActivateImeFnName`.
pub const IME_DECODER_ACTIVATE_IME_FN_NAME: &str = "ImeDecoderActivateIme";
/// `kImeDecoderProcessFnName`.
pub const IME_DECODER_PROCESS_FN_NAME: &str = "ImeDecoderProcess";
/// `kInitMojoModeFnName`.
pub const INIT_MOJO_MODE_FN_NAME: &str = "InitMojoMode";
/// `kCloseMojoModeFnName`.
pub const CLOSE_MOJO_MODE_FN_NAME: &str = "CloseMojoMode";
/// `kInitializeConnectionFactoryFnName`.
pub const INITIALIZE_CONNECTION_FACTORY_FN_NAME: &str = "InitializeConnectionFactoryV2";
/// `kIsInputMethodConnectedFnName`.
pub const IS_INPUT_METHOD_CONNECTED_FN_NAME: &str = "IsInputMethodConnected";
/// `kInitUserDataServiceFnName`.
pub const INIT_USER_DATA_SERVICE_FN_NAME: &str = "InitUserDataService";
/// `kProcessUserDataRequestFnName`.
pub const PROCESS_USER_DATA_REQUEST_FN_NAME: &str = "ProcessUserDataRequest";
/// `kDeleteSerializedProtoFnName`.
pub const DELETE_SERIALIZED_PROTO_FN_NAME: &str = "DeleteSerializedProto";

/// `SetImeEngineLoggerFn`.
pub type SetImeEngineLoggerFn = fn(ChromeLoggerFunc);
/// `InitProtoModeFn`.
pub type InitProtoModeFn = fn(&dyn ImeCrosPlatform);
/// `CloseProtoModeFn`.
pub type CloseProtoModeFn = fn();
/// `ImeDecoderSupportsFn`.
pub type ImeDecoderSupportsFn = fn(&[u8]) -> bool;
/// `ImeDecoderActivateImeFn`. The delegate is owned by the IME instance.
pub type ImeDecoderActivateImeFn = fn(&[u8], Box<dyn ImeClientDelegate>) -> bool;
/// `ImeDecoderProcessFn`.
pub type ImeDecoderProcessFn = fn(&[u8]);
/// `InitMojoModeFn`.
pub type InitMojoModeFn = fn(&dyn ImeCrosPlatform);
/// `CloseMojoModeFn`.
pub type CloseMojoModeFn = fn();
/// `InitializeConnectionFactoryFn`.
pub type InitializeConnectionFactoryFn = fn(usize) -> bool;
/// `IsInputMethodConnectedFn`.
pub type IsInputMethodConnectedFn = fn() -> bool;
/// `InitUserDataServiceFn`.
pub type InitUserDataServiceFn = fn(&dyn ImeCrosPlatform);
/// `ProcessUserDataRequestFn`. The result is owned by the library until it is
/// passed to [`DeleteSerializedProtoFn`].
pub type ProcessUserDataRequestFn = for<'a> fn(CSerializedProto<'a>) -> CSerializedProto<'static>;
/// `DeleteSerializedProtoFn`.
pub type DeleteSerializedProtoFn = for<'a> fn(CSerializedProto<'a>);

/// `ImeSharedLibraryWrapper::EntryPoints`. A `None` entry is a null pointer.
#[derive(Clone, Copy, Default)]
pub struct EntryPoints {
    /// `init_proto_mode`.
    pub init_proto_mode: Option<InitProtoModeFn>,
    /// `close_proto_mode`.
    pub close_proto_mode: Option<CloseProtoModeFn>,
    /// `proto_mode_supports`.
    pub proto_mode_supports: Option<ImeDecoderSupportsFn>,
    /// `proto_mode_activate_ime`.
    pub proto_mode_activate_ime: Option<ImeDecoderActivateImeFn>,
    /// `proto_mode_process`.
    pub proto_mode_process: Option<ImeDecoderProcessFn>,
    /// `init_mojo_mode`.
    pub init_mojo_mode: Option<InitMojoModeFn>,
    /// `close_mojo_mode`.
    pub close_mojo_mode: Option<CloseMojoModeFn>,
    /// `mojo_mode_initialize_connection_factory`.
    pub mojo_mode_initialize_connection_factory: Option<InitializeConnectionFactoryFn>,
    /// `mojo_mode_is_input_method_connected`.
    pub mojo_mode_is_input_method_connected: Option<IsInputMethodConnectedFn>,
    /// `init_user_data_service`.
    pub init_user_data_service: Option<InitUserDataServiceFn>,
    /// `process_user_data_request`.
    pub process_user_data_request: Option<ProcessUserDataRequestFn>,
    /// `delete_serialized_proto`.
    pub delete_serialized_proto: Option<DeleteSerializedProtoFn>,
}

/// An open shared library. Each getter is `dlsym` for one symbol.
pub trait NativeLibrary {
    /// `SetImeEngineLogger`.
    fn set_ime_engine_logger(&self) -> Option<SetImeEngineLoggerFn>;
    /// `InitProtoMode`.
    fn init_proto_mode(&self) -> Option<InitProtoModeFn>;
    /// `CloseProtoMode`.
    fn close_proto_mode(&self) -> Option<CloseProtoModeFn>;
    /// `ImeDecoderSupports`.
    fn ime_decoder_supports(&self) -> Option<ImeDecoderSupportsFn>;
    /// `ImeDecoderActivateIme`.
    fn ime_decoder_activate_ime(&self) -> Option<ImeDecoderActivateImeFn>;
    /// `ImeDecoderProcess`.
    fn ime_decoder_process(&self) -> Option<ImeDecoderProcessFn>;
    /// `InitMojoMode`.
    fn init_mojo_mode(&self) -> Option<InitMojoModeFn>;
    /// `CloseMojoMode`.
    fn close_mojo_mode(&self) -> Option<CloseMojoModeFn>;
    /// `InitializeConnectionFactoryV2`.
    fn initialize_connection_factory_v2(&self) -> Option<InitializeConnectionFactoryFn>;
    /// `IsInputMethodConnected`.
    fn is_input_method_connected(&self) -> Option<IsInputMethodConnectedFn>;
    /// `InitUserDataService`.
    fn init_user_data_service(&self) -> Option<InitUserDataServiceFn>;
    /// `ProcessUserDataRequest`.
    fn process_user_data_request(&self) -> Option<ProcessUserDataRequestFn>;
    /// `DeleteSerializedProto`.
    fn delete_serialized_proto(&self) -> Option<DeleteSerializedProtoFn>;
}

/// Opens a shared library. The error is the text of `GetError()->ToString()`.
pub trait NativeLibraryLoader {
    /// `base::ScopedNativeLibrary(path)`, with `is_valid()` as `Ok`.
    fn open(&self, path: &Path) -> Result<Box<dyn NativeLibrary>, String>;
}

thread_local! {
    /// `ImeSharedLibraryWrapperImpl::GetInstance`'s instance, one per thread.
    static INSTANCE: std::cell::RefCell<Option<ImeSharedLibraryWrapperImpl>> =
        const { std::cell::RefCell::new(None) };
}

/// `ImeSharedLibraryWrapper`.
pub trait ImeSharedLibraryWrapper {
    /// `MaybeLoadThenReturnEntryPoints`: loads the library on first use and
    /// returns its entry points, or `None` if it can not be loaded.
    fn maybe_load_then_return_entry_points(&mut self) -> Option<EntryPoints>;
}

/// `ImeSharedLibraryWrapperImpl`.
pub struct ImeSharedLibraryWrapperImpl {
    loader: Box<dyn NativeLibraryLoader>,
    // `base::SysInfo::IsRunningOnChromeOS()`, which decides whether a failure to
    // load is logged.
    running_on_chromeos: bool,
    library: Option<Box<dyn NativeLibrary>>,
    entry_points: Option<EntryPoints>,
}

impl ImeSharedLibraryWrapperImpl {
    /// The constructor.
    pub fn new(loader: Box<dyn NativeLibraryLoader>, running_on_chromeos: bool) -> Self {
        Self {
            loader,
            running_on_chromeos,
            library: None,
            entry_points: None,
        }
    }

    /// `GetInstance`: runs `f` with this thread's instance. The instance is
    /// created on first use, with the loader that `make_loader` returns.
    pub fn get_instance<R>(
        make_loader: impl FnOnce() -> Box<dyn NativeLibraryLoader>,
        running_on_chromeos: bool,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let wrapper =
                instance.get_or_insert_with(|| Self::new(make_loader(), running_on_chromeos));
            f(wrapper)
        })
    }
}

impl ImeSharedLibraryWrapper for ImeSharedLibraryWrapperImpl {
    fn maybe_load_then_return_entry_points(&mut self) -> Option<EntryPoints> {
        if let Some(entry_points) = self.entry_points {
            return Some(entry_points);
        }
        let path = get_ime_decoder_lib_path();
        let library = match self.loader.open(&path) {
            Ok(library) => library,
            Err(error) => {
                if self.running_on_chromeos {
                    emit(
                        LogSeverity::Error,
                        &format!(
                            "Failed to load decoder shared library from: {}, error: {}",
                            path.display(),
                            error
                        ),
                    );
                }
                return None;
            }
        };
        let entry_points = EntryPoints {
            init_proto_mode: library.init_proto_mode(),
            close_proto_mode: library.close_proto_mode(),
            proto_mode_supports: library.ime_decoder_supports(),
            proto_mode_activate_ime: library.ime_decoder_activate_ime(),
            proto_mode_process: library.ime_decoder_process(),
            init_mojo_mode: library.init_mojo_mode(),
            close_mojo_mode: library.close_mojo_mode(),
            mojo_mode_initialize_connection_factory: library.initialize_connection_factory_v2(),
            mojo_mode_is_input_method_connected: library.is_input_method_connected(),
            init_user_data_service: library.init_user_data_service(),
            process_user_data_request: library.process_user_data_request(),
            delete_serialized_proto: library.delete_serialized_proto(),
        };
        if entry_points.init_proto_mode.is_none()
            || entry_points.close_proto_mode.is_none()
            || entry_points.proto_mode_supports.is_none()
            || entry_points.proto_mode_activate_ime.is_none()
            || entry_points.proto_mode_process.is_none()
            || entry_points.init_mojo_mode.is_none()
            || entry_points.close_mojo_mode.is_none()
            || entry_points.mojo_mode_is_input_method_connected.is_none()
            || entry_points
                .mojo_mode_initialize_connection_factory
                .is_none()
        {
            return None;
        }
        match library.set_ime_engine_logger() {
            Some(logger_setter) => logger_setter(ime_logger_bridge),
            None => emit(
                LogSeverity::Warning,
                "Failed to set a Chrome Logger for decoder DSO.",
            ),
        }
        self.library = Some(library);
        self.entry_points = Some(entry_points);
        Some(entry_points)
    }
}

/// `GetImeDecoderLibPath`.
pub fn get_ime_decoder_lib_path() -> PathBuf {
    let lib_dir = if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        "/usr/lib64"
    } else {
        "/usr/lib"
    };
    Path::new(lib_dir).join("libimedecoder.so")
}

/// `ImeLoggerBridge`: passes the library's log messages to the standard log.
/// The message is text in the log, so invalid UTF-8 is replaced in the log.
///
/// # Panics
///
/// Panics for `LOGGING_FATAL`, as `LOG(FATAL)` does, and for any other severity,
/// as `NOTREACHED` does.
pub fn ime_logger_bridge(severity: i32, message: &[u8]) {
    let text = String::from_utf8_lossy(message);
    match severity {
        // LOGGING_INFO: nothing is logged.
        0 => {}
        // LOGGING_WARNING.
        1 => emit(LogSeverity::Warning, &text),
        // LOGGING_ERROR.
        2 => emit(LogSeverity::Error, &text),
        // LOGGING_FATAL.
        3 => {
            emit(LogSeverity::Fatal, &text);
            panic!("LOG(FATAL) from the IME shared library: {text}");
        }
        _ => panic!("NOTREACHED: unknown IME logging severity {severity}"),
    }
}

/// Writes a message to the standard log at `severity`.
fn emit(severity: LogSeverity, message: &str) {
    let mut log = ScopedLogMessage::new(file!(), line!() as i32, severity);
    log.stream().push_str(message);
}
