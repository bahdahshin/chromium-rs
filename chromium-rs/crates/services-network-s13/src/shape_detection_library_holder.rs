// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/shape_detection/shape_detection_library_holder.h` and `.cc`.
//!
//! The C++ loads `libshape_detection_internal.so` with `dlopen`. That is not
//! safe Rust, so the loading is the [`NativeLibraryLoader`] trait, which the
//! caller supplies. The rest of the logic is ported: the path, the symbol
//! lookup, and the singleton. The C++ `LOG(ERROR)` lines are dropped, since
//! this crate has no logging. The singleton is per thread, since the C++ one is
//! process-wide and the holder is not `Send`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::chrome_shape_detection_api::ChromeShapeDetectionAPI;

/// `kChromeShapeDetectionLibraryName`.
const CHROME_SHAPE_DETECTION_LIBRARY_NAME: &str = "shape_detection_internal";

/// `GetChromeShapeDetectionPath()`: the library in the module directory, which
/// the caller gives. The C++ CHECKs that `base::DIR_MODULE` can be read, so a
/// missing directory is the caller's to handle.
pub fn get_chrome_shape_detection_path(module_dir: &Path) -> PathBuf {
    // `base::GetNativeLibraryName` on Linux.
    module_dir.join(format!("lib{CHROME_SHAPE_DETECTION_LIBRARY_NAME}.so"))
}

/// The result of looking up `GetChromeShapeDetectionAPI` in a loaded library.
pub enum ApiLookup {
    /// The symbol is not in the library.
    MissingSymbol,
    /// The function returned null.
    NullApi,
    /// The API that the library returned.
    Api(Rc<dyn ChromeShapeDetectionAPI>),
}

/// The loaded library, the `base::ScopedNativeLibrary`. Dropping it unloads the
/// library.
pub trait NativeLibrary {
    /// `GetFunctionPointer("GetChromeShapeDetectionAPI")`, then the call.
    fn chrome_shape_detection_api(&self) -> ApiLookup;
}

/// `base::LoadNativeLibrary`, which the caller supplies.
pub trait NativeLibraryLoader {
    /// Loads the library at `path`. The error is the text that the C++ logs.
    fn load(&self, path: &Path) -> Result<Box<dyn NativeLibrary>, String>;
}

/// `ShapeDetectionLibraryHolder`.
pub struct ShapeDetectionLibraryHolder {
    /// Keeps the library loaded while the API is used.
    _library: Box<dyn NativeLibrary>,
    api: Rc<dyn ChromeShapeDetectionAPI>,
}

impl ShapeDetectionLibraryHolder {
    /// The private constructor of the C++ class, which takes a `PassKey`.
    fn new(library: Box<dyn NativeLibrary>, api: Rc<dyn ChromeShapeDetectionAPI>) -> Self {
        Self {
            _library: library,
            api,
        }
    }

    /// `api()`: the functions of the library.
    pub fn api(&self) -> &dyn ChromeShapeDetectionAPI {
        self.api.as_ref()
    }

    /// `Create()`: loads the library at `path`. `None` if the load fails, the
    /// symbol is missing, or the function returns null.
    fn create(loader: &dyn NativeLibraryLoader, path: &Path) -> Option<Self> {
        let library = loader.load(path).ok()?;
        match library.chrome_shape_detection_api() {
            ApiLookup::Api(api) => Some(Self::new(library, api)),
            ApiLookup::MissingSymbol | ApiLookup::NullApi => None,
        }
    }
}

thread_local! {
    /// The `NoDestructor` of `GetInstance()`. The outer `Option` says whether
    /// the holder was created yet, and the inner one whether it could be.
    static INSTANCE: RefCell<Option<Option<Rc<ShapeDetectionLibraryHolder>>>> =
        const { RefCell::new(None) };
}

/// `ShapeDetectionLibraryHolder::GetInstance()`: the holder, created on the
/// first call with the library at `path`. `None` if the library could not be
/// loaded. Later calls return the first result, whatever their arguments.
pub fn get_instance(
    loader: &dyn NativeLibraryLoader,
    path: &Path,
) -> Option<Rc<ShapeDetectionLibraryHolder>> {
    if let Some(created) = INSTANCE.with(|instance| instance.borrow().clone()) {
        return created;
    }
    // The loader is the caller's code, so it runs without the borrow. A call
    // from inside it sees no instance yet, and the first one to finish wins.
    let created = ShapeDetectionLibraryHolder::create(loader, path).map(Rc::new);
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        if instance.is_none() {
            *instance = Some(created.clone());
        }
        instance.clone().flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A library whose function returns null, so that no API is made.
    struct NullApiLibrary;

    impl NativeLibrary for NullApiLibrary {
        fn chrome_shape_detection_api(&self) -> ApiLookup {
            ApiLookup::NullApi
        }
    }

    /// A loader that calls `get_instance` again while it loads, once.
    struct ReentrantLoader {
        loads: Cell<usize>,
        nested_result: RefCell<Option<bool>>,
    }

    impl NativeLibraryLoader for ReentrantLoader {
        fn load(&self, path: &Path) -> Result<Box<dyn NativeLibrary>, String> {
            let loads = self.loads.get();
            self.loads.set(loads + 1);
            if loads == 0 {
                // The borrow of the singleton is not held here, so this does
                // not panic. The inner call sees no instance yet.
                let nested = get_instance(self, path);
                *self.nested_result.borrow_mut() = Some(nested.is_none());
            }
            Ok(Box::new(NullApiLibrary))
        }
    }

    #[test]
    fn loader_may_call_get_instance_again() {
        let loader = ReentrantLoader {
            loads: Cell::new(0),
            nested_result: RefCell::new(None),
        };
        let path = Path::new("/opt/chrome/libshape_detection_internal.so");
        assert!(get_instance(&loader, path).is_none());
        assert_eq!(*loader.nested_result.borrow(), Some(true));
        assert_eq!(loader.loads.get(), 2);
    }

    #[test]
    fn library_is_in_the_module_directory_with_the_native_name() {
        assert_eq!(
            get_chrome_shape_detection_path(Path::new("/opt/chrome")),
            PathBuf::from("/opt/chrome/libshape_detection_internal.so")
        );
    }
}
