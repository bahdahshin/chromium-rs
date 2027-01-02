// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/lifetime/xsmp_api_linux.{h,cc}`: the types and the
//! constants of the X session management protocol, the error handlers, and the
//! loading of the API.
//!
//! `XsmpApi::get` and `load` are the logic of `XsmpApi::Get`, `Load` and
//! `LoadSymbol`. The dynamic loader is not in this crate, since it needs
//! `unsafe` code. The caller supplies it through [`XsmpLoader`], with the two
//! calls that the C++ makes (`dlopen` and `dlsym`) and the keeping of a library
//! loaded.
//!
//! The C++ pointers (`void*`, `_IceConn*`, `_SmcConn*`, `char*`, `int*`) are
//! `usize` handles here, which the caller of the library gives out.

use std::sync::OnceLock;

/// `IcePointer`, an opaque pointer as a handle.
pub type IcePointer = usize;
/// `SmPointer`, an opaque pointer as a handle.
pub type SmPointer = usize;
/// `IceConn`, a connection as a handle.
pub type IceConn = usize;
/// `SmcConn`, a connection as a handle.
pub type SmcConn = usize;
/// Any other pointer of the C API (`char*`, `int*`, `char**`, `SmProp**`,
/// `SmcCallbacks*`), as a handle.
pub type CPointer = usize;

/// `IceProcessMessagesStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IceProcessMessagesStatus {
    IceProcessMessagesSuccess = 0,
    IceProcessMessagesIOError = 1,
    IceProcessMessagesConnectionClosed = 2,
}

/// `SmcCloseStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SmcCloseStatus {
    SmcClosedNow = 0,
    SmcClosedASAP = 1,
    SmcConnectionInUse = 2,
}

/// `SmPropValue`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmPropValue {
    pub length: i32,
    pub value: SmPointer,
}

/// `SmProp`. The name and the type are strings; the values are listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmProp {
    pub name: String,
    pub type_name: String,
    pub vals: Vec<SmPropValue>,
}

/// `SmcSaveYourselfProc`.
pub type SmcSaveYourselfProc = fn(SmcConn, SmPointer, i32, i32, i32, i32);
/// `SmcDieProc`.
pub type SmcDieProc = fn(SmcConn, SmPointer);
/// `SmcSaveCompleteProc`.
pub type SmcSaveCompleteProc = fn(SmcConn, SmPointer);
/// `SmcShutdownCancelledProc`.
pub type SmcShutdownCancelledProc = fn(SmcConn, SmPointer);

/// `IceIOErrorHandler`.
pub type IceIOErrorHandler = fn(IceConn);
/// `IceErrorHandler`.
pub type IceErrorHandler = fn(IceConn, i32, i32, u64, i32, i32, IcePointer);
/// `SmcErrorHandler`.
pub type SmcErrorHandler = fn(SmcConn, i32, i32, u64, i32, i32, SmPointer);

/// The setter `IceSetIOErrorHandler`: it returns the handler that it replaces.
pub type IceSetIoErrorHandlerFn = fn(IceIOErrorHandler) -> IceIOErrorHandler;
/// The setter `IceSetErrorHandler`: it returns the handler that it replaces.
pub type IceSetErrorHandlerFn = fn(IceErrorHandler) -> IceErrorHandler;
/// The setter `SmcSetErrorHandler`: it returns the handler that it replaces.
pub type SmcSetErrorHandlerFn = fn(SmcErrorHandler) -> SmcErrorHandler;

/// `SmcCallbacks::save_yourself` and the other three members: a callback that
/// may be unset, with its client data. The client data is kept even when the
/// callback is unset, as in the C struct.
#[derive(Clone, Copy, Debug)]
pub struct SmcCallback<F> {
    pub callback: Option<F>,
    pub client_data: SmPointer,
}

impl<F> Default for SmcCallback<F> {
    fn default() -> Self {
        Self {
            callback: None,
            client_data: 0,
        }
    }
}

/// `SmcCallbacks`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmcCallbacks {
    pub save_yourself: SmcCallback<SmcSaveYourselfProc>,
    pub die: SmcCallback<SmcDieProc>,
    pub save_complete: SmcCallback<SmcSaveCompleteProc>,
    pub shutdown_cancelled: SmcCallback<SmcShutdownCancelledProc>,
}

pub const SM_PROTO_MAJOR: i32 = 1;
pub const SM_PROTO_MINOR: i32 = 0;
pub const SM_SAVE_GLOBAL: i32 = 0;
pub const SM_RESTART_IF_RUNNING: u8 = 0;
pub const SMC_SAVE_YOURSELF_PROC_MASK: u64 = 1 << 0;
pub const SMC_DIE_PROC_MASK: u64 = 1 << 1;
pub const SMC_SAVE_COMPLETE_PROC_MASK: u64 = 1 << 2;
pub const SMC_SHUTDOWN_CANCELLED_PROC_MASK: u64 = 1 << 3;
pub const SM_CLONE_COMMAND: &str = "CloneCommand";
pub const SM_PROGRAM: &str = "Program";
pub const SM_RESTART_COMMAND: &str = "RestartCommand";
pub const SM_RESTART_STYLE_HINT: &str = "RestartStyleHint";
pub const SM_USER_ID: &str = "UserID";
pub const SM_CARD8: &str = "CARD8";
pub const SM_ARRAY8: &str = "ARRAY8";
pub const SM_LIST_OF_ARRAY8: &str = "LISTofARRAY8";

/// `SmcOpenConnection`.
pub type SmcOpenConnectionFn =
    fn(CPointer, SmPointer, i32, i32, u64, CPointer, CPointer, CPointer, i32, CPointer) -> SmcConn;

/// `IceProcessMessages`.
pub type IceProcessMessagesFn = fn(IceConn, IcePointer, CPointer) -> IceProcessMessagesStatus;

/// The functions of the ICE and SM libraries that the crate calls. A field is
/// `None` until it is loaded, as in the C struct, where it is `nullptr`.
#[derive(Clone, Copy, Debug, Default)]
pub struct XsmpApi {
    pub connection_number: Option<fn(IceConn) -> i32>,
    pub process_messages: Option<IceProcessMessagesFn>,
    pub open_connection: Option<SmcOpenConnectionFn>,
    pub close_connection: Option<fn(SmcConn, i32, CPointer) -> SmcCloseStatus>,
    pub get_ice_connection: Option<fn(SmcConn) -> IceConn>,
    pub save_yourself_done: Option<fn(SmcConn, i32)>,
    pub set_properties: Option<fn(SmcConn, i32, CPointer)>,
}

/// The calls of the dynamic loader that `XsmpApi::get` makes.
///
/// A real implementation calls `dlopen(name, RTLD_LAZY | RTLD_LOCAL)` and
/// `dlsym`, and returns the symbol as the function type `F`. It needs `unsafe`
/// code, so it is written outside this crate.
pub trait XsmpLoader {
    /// A library that is open.
    type Library;

    /// `dlopen(name, RTLD_LAZY | RTLD_LOCAL)`. `None` if the library is not
    /// valid.
    fn open_library(&self, name: &str) -> Option<Self::Library>;

    /// `LoadSymbol`: the symbol `name` of `library`, as `F`. `None` if the
    /// library has no such symbol.
    fn load_symbol<F: Copy + 'static>(&self, library: &Self::Library, name: &str) -> Option<F>;

    /// Keeps `library` loaded until the end of the process. The C++ releases
    /// its `ScopedNativeLibrary`, since the function pointers point into it.
    fn keep_loaded(&self, library: Self::Library);
}

/// `OnIceIOError`: the handler that the API installs in place of the one that
/// exits. It does nothing.
pub fn on_ice_io_error(_ice_conn: IceConn) {}

/// `OnIceError`: the ICE error handler. It does nothing.
pub fn on_ice_error(
    _ice_conn: IceConn,
    _swap: i32,
    _offending_minor_opcode: i32,
    _offending_sequence: u64,
    _error_class: i32,
    _severity: i32,
    _values: IcePointer,
) {
}

/// `OnSmcError`: the SMC error handler. It does nothing.
pub fn on_smc_error(
    _smc_conn: SmcConn,
    _swap: i32,
    _offending_minor_opcode: i32,
    _offending_sequence: u64,
    _error_class: i32,
    _severity: i32,
    _values: SmPointer,
) {
}

impl XsmpApi {
    /// `XsmpApi::Get`: the API, loaded by the first call. `cell` is held by the
    /// caller, as the C++ function-local static is. The first call decides the
    /// result, also when it is `None`, and later calls return the same value.
    pub fn get<'a, L: XsmpLoader>(
        cell: &'a OnceLock<Option<XsmpApi>>,
        loader: &L,
    ) -> Option<&'a XsmpApi> {
        cell.get_or_init(|| load(loader)).as_ref()
    }
}

/// `Load`: opens libICE and libSM, loads the symbols, and installs the error
/// handlers that do nothing. Returns `None` if a library or a symbol is missing.
/// The handlers are installed only when every symbol is there.
pub fn load<L: XsmpLoader>(loader: &L) -> Option<XsmpApi> {
    let ice_lib = loader.open_library("libICE.so.6")?;
    let sm_lib = loader.open_library("libSM.so.6")?;

    // The symbols are loaded in the order of the C++ chain, so the first missing
    // one ends the load.
    let connection_number: fn(IceConn) -> i32 =
        loader.load_symbol(&ice_lib, "IceConnectionNumber")?;
    let process_messages: IceProcessMessagesFn =
        loader.load_symbol(&ice_lib, "IceProcessMessages")?;
    let set_ice_io_err: IceSetIoErrorHandlerFn =
        loader.load_symbol(&ice_lib, "IceSetIOErrorHandler")?;
    let set_ice_err: IceSetErrorHandlerFn = loader.load_symbol(&ice_lib, "IceSetErrorHandler")?;
    let open_connection: SmcOpenConnectionFn = loader.load_symbol(&sm_lib, "SmcOpenConnection")?;
    let close_connection: fn(SmcConn, i32, CPointer) -> SmcCloseStatus =
        loader.load_symbol(&sm_lib, "SmcCloseConnection")?;
    let get_ice_connection: fn(SmcConn) -> IceConn =
        loader.load_symbol(&sm_lib, "SmcGetIceConnection")?;
    let save_yourself_done: fn(SmcConn, i32) =
        loader.load_symbol(&sm_lib, "SmcSaveYourselfDone")?;
    let set_smc_err: SmcSetErrorHandlerFn = loader.load_symbol(&sm_lib, "SmcSetErrorHandler")?;
    let set_properties: fn(SmcConn, i32, CPointer) =
        loader.load_symbol(&sm_lib, "SmcSetProperties")?;

    // Ensure a crashed or misbehaving session manager never terminates the
    // browser. The handlers that the libraries return are not needed.
    set_ice_io_err(on_ice_io_error);
    set_ice_err(on_ice_error);
    set_smc_err(on_smc_error);

    // Keep both libraries loaded for the lifetime of the process, since `api`
    // holds function pointers into them.
    loader.keep_loaded(ice_lib);
    loader.keep_loaded(sm_lib);
    Some(XsmpApi {
        connection_number: Some(connection_number),
        process_messages: Some(process_messages),
        open_connection: Some(open_connection),
        close_connection: Some(close_connection),
        get_ice_connection: Some(get_ice_connection),
        save_yourself_done: Some(save_yourself_done),
        set_properties: Some(set_properties),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::Any;
    use std::cell::RefCell;
    use std::collections::HashMap;

    type Symbols = HashMap<&'static str, Box<dyn Any>>;

    thread_local! {
        /// The handlers that the fake setters were given, as addresses.
        static INSTALLED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }

    fn installed() -> Vec<usize> {
        INSTALLED.with(|installed| installed.borrow().clone())
    }

    fn boxed<T: Any>(value: T) -> Box<dyn Any> {
        Box::new(value)
    }

    // Each fake returns a value of its own, so that a test can tell which symbol
    // was loaded under which name.

    fn fake_connection_number(_: IceConn) -> i32 {
        42
    }

    fn fake_process_messages(_: IceConn, _: IcePointer, _: CPointer) -> IceProcessMessagesStatus {
        IceProcessMessagesStatus::IceProcessMessagesConnectionClosed
    }

    fn fake_set_ice_io_error_handler(handler: IceIOErrorHandler) -> IceIOErrorHandler {
        INSTALLED.with(|installed| installed.borrow_mut().push(handler as usize));
        handler
    }

    fn fake_set_ice_error_handler(handler: IceErrorHandler) -> IceErrorHandler {
        INSTALLED.with(|installed| installed.borrow_mut().push(handler as usize));
        handler
    }

    fn fake_set_smc_error_handler(handler: SmcErrorHandler) -> SmcErrorHandler {
        INSTALLED.with(|installed| installed.borrow_mut().push(handler as usize));
        handler
    }

    #[allow(clippy::too_many_arguments)]
    fn fake_open_connection(
        _: CPointer,
        _: SmPointer,
        _: i32,
        _: i32,
        _: u64,
        _: CPointer,
        _: CPointer,
        _: CPointer,
        _: i32,
        _: CPointer,
    ) -> SmcConn {
        5
    }

    fn fake_close_connection(_: SmcConn, _: i32, _: CPointer) -> SmcCloseStatus {
        SmcCloseStatus::SmcConnectionInUse
    }

    fn fake_get_ice_connection(_: SmcConn) -> IceConn {
        7
    }

    fn fake_save_yourself_done(_: SmcConn, _: i32) {}

    fn fake_set_properties(_: SmcConn, _: i32, _: CPointer) {}

    /// The symbols of libICE, without `skip`.
    fn ice_symbols(skip: &str) -> Symbols {
        let all: Vec<(&'static str, Box<dyn Any>)> = vec![
            (
                "IceConnectionNumber",
                boxed(fake_connection_number as fn(IceConn) -> i32),
            ),
            (
                "IceProcessMessages",
                boxed(
                    fake_process_messages
                        as fn(IceConn, IcePointer, CPointer) -> IceProcessMessagesStatus,
                ),
            ),
            (
                "IceSetIOErrorHandler",
                boxed(fake_set_ice_io_error_handler as IceSetIoErrorHandlerFn),
            ),
            (
                "IceSetErrorHandler",
                boxed(fake_set_ice_error_handler as IceSetErrorHandlerFn),
            ),
        ];
        all.into_iter().filter(|(name, _)| *name != skip).collect()
    }

    /// The symbols of libSM, without `skip`.
    fn sm_symbols(skip: &str) -> Symbols {
        let all: Vec<(&'static str, Box<dyn Any>)> = vec![
            (
                "SmcOpenConnection",
                boxed(
                    fake_open_connection
                        as fn(
                            CPointer,
                            SmPointer,
                            i32,
                            i32,
                            u64,
                            CPointer,
                            CPointer,
                            CPointer,
                            i32,
                            CPointer,
                        ) -> SmcConn,
                ),
            ),
            (
                "SmcCloseConnection",
                boxed(fake_close_connection as fn(SmcConn, i32, CPointer) -> SmcCloseStatus),
            ),
            (
                "SmcGetIceConnection",
                boxed(fake_get_ice_connection as fn(SmcConn) -> IceConn),
            ),
            (
                "SmcSaveYourselfDone",
                boxed(fake_save_yourself_done as fn(SmcConn, i32)),
            ),
            (
                "SmcSetErrorHandler",
                boxed(fake_set_smc_error_handler as SmcSetErrorHandlerFn),
            ),
            (
                "SmcSetProperties",
                boxed(fake_set_properties as fn(SmcConn, i32, CPointer)),
            ),
        ];
        all.into_iter().filter(|(name, _)| *name != skip).collect()
    }

    /// A loader with the libraries that are given. `None` means that the
    /// library is missing.
    struct FakeLoader {
        libraries: HashMap<&'static str, Symbols>,
        kept: RefCell<Vec<String>>,
    }

    impl FakeLoader {
        fn new(ice: Option<Symbols>, sm: Option<Symbols>) -> Self {
            let mut libraries = HashMap::new();
            if let Some(ice) = ice {
                libraries.insert("libICE.so.6", ice);
            }
            if let Some(sm) = sm {
                libraries.insert("libSM.so.6", sm);
            }
            Self {
                libraries,
                kept: RefCell::new(Vec::new()),
            }
        }

        fn complete() -> Self {
            Self::new(Some(ice_symbols("")), Some(sm_symbols("")))
        }
    }

    impl XsmpLoader for FakeLoader {
        type Library = String;

        fn open_library(&self, name: &str) -> Option<String> {
            self.libraries.contains_key(name).then(|| name.to_string())
        }

        fn load_symbol<F: Copy + 'static>(&self, library: &String, name: &str) -> Option<F> {
            self.libraries
                .get(library.as_str())?
                .get(name)?
                .downcast_ref::<F>()
                .copied()
        }

        fn keep_loaded(&self, library: String) {
            self.kept.borrow_mut().push(library);
        }
    }

    #[test]
    fn protocol_constants() {
        assert_eq!(SM_PROTO_MAJOR, 1);
        assert_eq!(SM_PROTO_MINOR, 0);
        assert_eq!(SMC_SAVE_YOURSELF_PROC_MASK, 1);
        assert_eq!(SMC_DIE_PROC_MASK, 2);
        assert_eq!(SMC_SAVE_COMPLETE_PROC_MASK, 4);
        assert_eq!(SMC_SHUTDOWN_CANCELLED_PROC_MASK, 8);
        assert_eq!(SM_LIST_OF_ARRAY8, "LISTofARRAY8");
    }

    #[test]
    fn status_values() {
        assert_eq!(
            IceProcessMessagesStatus::IceProcessMessagesConnectionClosed as i32,
            2
        );
        assert_eq!(SmcCloseStatus::SmcConnectionInUse as i32, 2);
    }

    #[test]
    fn loads_all_symbols() {
        let loader = FakeLoader::complete();
        let api = load(&loader).expect("both libraries have every symbol");
        // Each field holds the symbol of its own name, as the C++ test checks
        // against `dlsym`. The symbols are compared by address.
        assert_eq!(
            api.connection_number.map(|f| f as usize),
            Some(fake_connection_number as *const () as usize)
        );
        assert_eq!(
            api.process_messages.map(|f| f as usize),
            Some(fake_process_messages as *const () as usize)
        );
        assert_eq!(
            api.open_connection.map(|f| f as usize),
            Some(fake_open_connection as *const () as usize)
        );
        assert_eq!(
            api.close_connection.map(|f| f as usize),
            Some(fake_close_connection as *const () as usize)
        );
        assert_eq!(
            api.get_ice_connection.map(|f| f as usize),
            Some(fake_get_ice_connection as *const () as usize)
        );
        assert_eq!(
            api.save_yourself_done.map(|f| f as usize),
            Some(fake_save_yourself_done as *const () as usize)
        );
        assert_eq!(
            api.set_properties.map(|f| f as usize),
            Some(fake_set_properties as *const () as usize)
        );
    }

    #[test]
    fn installs_the_error_handlers_after_the_symbols() {
        let loader = FakeLoader::complete();
        assert!(load(&loader).is_some());
        assert_eq!(
            installed(),
            vec![
                on_ice_io_error as IceIOErrorHandler as usize,
                on_ice_error as IceErrorHandler as usize,
                on_smc_error as SmcErrorHandler as usize,
            ]
        );
        assert_eq!(
            loader.kept.borrow().as_slice(),
            ["libICE.so.6".to_string(), "libSM.so.6".to_string()]
        );
    }

    #[test]
    fn missing_library_gives_none_and_installs_nothing() {
        let no_sm = FakeLoader::new(Some(ice_symbols("")), None);
        assert!(load(&no_sm).is_none());
        let no_ice = FakeLoader::new(None, Some(sm_symbols("")));
        assert!(load(&no_ice).is_none());
        assert!(installed().is_empty());
        assert!(no_sm.kept.borrow().is_empty());
    }

    #[test]
    fn missing_symbol_gives_none_and_installs_nothing() {
        // Each library is missing one symbol in turn.
        for name in ["IceConnectionNumber", "IceSetErrorHandler"] {
            let loader = FakeLoader::new(Some(ice_symbols(name)), Some(sm_symbols("")));
            assert!(load(&loader).is_none(), "{name}");
        }
        for name in ["SmcSetProperties", "SmcSetErrorHandler"] {
            let loader = FakeLoader::new(Some(ice_symbols("")), Some(sm_symbols(name)));
            assert!(load(&loader).is_none(), "{name}");
        }
        assert!(installed().is_empty());
    }

    #[test]
    fn get_loads_once_and_returns_the_same_api() {
        let cell = OnceLock::new();
        let first = XsmpApi::get(&cell, &FakeLoader::complete()).expect("loaded");
        // A later loader is not asked: the first result stays.
        let second = XsmpApi::get(&cell, &FakeLoader::new(None, None)).expect("still loaded");
        assert!(std::ptr::eq(first, second));
        assert_eq!(installed().len(), 3);
    }

    #[test]
    fn get_keeps_a_failed_load() {
        let cell = OnceLock::new();
        assert!(XsmpApi::get(&cell, &FakeLoader::new(None, None)).is_none());
        assert!(XsmpApi::get(&cell, &FakeLoader::complete()).is_none());
        assert!(installed().is_empty());
    }
}
