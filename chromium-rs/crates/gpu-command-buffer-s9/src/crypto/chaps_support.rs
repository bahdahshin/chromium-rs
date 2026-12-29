// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/chaps_support.h` and `crypto/chaps_support.cc`.
//!
//! The functions call NSS (`SECMOD_*`, `PK11_GetModule`, `LoadNSSModule`) and
//! `dlopen`. Those are not in any crate, so they are the methods of the trait
//! [`ChapsPlatform`], which the caller implements. The logic that this file
//! adds around the calls is ported here.

/// `kChapsModuleName`: the common name of the Chaps module.
pub const CHAPS_MODULE_NAME: &str = "Chaps";

/// `kChapsPath`: the library that the module is loaded from.
pub const CHAPS_PATH: &str = "libchaps.so";

/// The module parameters of `LoadChaps`. See the PKCS11 module spec of Mozilla.
/// `slotFlags=[PublicCerts]`: certificates and public keys can be read
/// without a `C_Login` call. `askpw=only`: authenticate only when needed.
pub const CHAPS_MODULE_PARAMS: &str = "NSS=\"slotParams=(0={slotFlags=[PublicCerts] askpw=only})\"";

/// The NSS and `dlopen` calls that this file makes.
pub trait ChapsPlatform {
    /// `SECMODModule`.
    type Module;
    /// `PK11SlotInfo`, the owned slot (`ScopedPK11Slot`).
    type Slot;
    /// The handle that `dlopen` returns.
    type Handle;

    /// Whether this is a component build (`defined(COMPONENT_BUILD)`). Only a
    /// component build preloads the library.
    fn component_build(&self) -> bool;

    /// `dlopen(kChapsPath, RTLD_LOCAL | RTLD_NOW | RTLD_DEEPBIND)`. `None` when
    /// the library could not be opened.
    fn dlopen_chaps_deepbind(&mut self) -> Option<Self::Handle>;

    /// `dlclose(handle)`.
    fn dlclose(&mut self, handle: Self::Handle);

    /// `LoadNSSModule(name, path, params)`. `None` when NSS fails.
    fn load_nss_module(&mut self, name: &str, path: &str, params: &str) -> Option<Self::Module>;

    /// `SECMOD_UpdateSlotList(module)`: `Err` when it fails.
    fn update_slot_list(&mut self, module: &Self::Module) -> Result<(), i32>;

    /// `SECMOD_LookupSlot(module->moduleID, slot_id)`.
    fn lookup_slot(&mut self, module: &Self::Module, slot_id: u64) -> Option<Self::Slot>;

    /// `module->commonName`, as the bytes up to the first NUL.
    fn common_name<'m>(&self, module: &'m Self::Module) -> &'m [u8];

    /// `PK11_GetModule(slot)`.
    fn module_of_slot<'s>(&self, slot: &'s Self::Slot) -> Option<&'s Self::Module>;
}

/// `ScopedChapsLoadFixup`: in a component build, loads the library with
/// `RTLD_DEEPBIND` for the duration of the NSS load, and closes it afterwards.
/// `LoadNSSModule` takes a second reference, so the close does not unload it.
/// Outside a component build it does nothing.
fn with_chaps_load_fixup<P: ChapsPlatform, R>(
    platform: &mut P,
    load: impl FnOnce(&mut P) -> R,
) -> R {
    let handle = if platform.component_build() {
        platform.dlopen_chaps_deepbind()
    } else {
        None
    };
    let result = load(platform);
    if let Some(handle) = handle {
        platform.dlclose(handle);
    }
    result
}

/// `LoadChaps()`: loads the Chaps module for this NSS session. Returns `None`
/// when NSS does not load it.
pub fn load_chaps<P: ChapsPlatform>(platform: &mut P) -> Option<P::Module> {
    with_chaps_load_fixup(platform, |platform| {
        platform.load_nss_module(CHAPS_MODULE_NAME, CHAPS_PATH, CHAPS_MODULE_PARAMS)
    })
}

/// `GetChapsSlot(chaps_module, slot_id)`: returns the slot with `slot_id` of
/// the module. The slot list is updated first. `None` when the slot is not
/// found.
pub fn get_chaps_slot<P: ChapsPlatform>(
    platform: &mut P,
    chaps_module: &P::Module,
    slot_id: u64,
) -> Option<P::Slot> {
    // A failed update is logged in C++ (LOG(ERROR) with PORT_GetError) and
    // the lookup goes on. The log line is not written here.
    let _ = platform.update_slot_list(chaps_module);
    platform.lookup_slot(chaps_module, slot_id)
}

/// `IsChapsModule(pk11_module)`: true when the module has the common name
/// "Chaps". A null module is not the Chaps module.
pub fn is_chaps_module<P: ChapsPlatform>(platform: &P, pk11_module: Option<&P::Module>) -> bool {
    match pk11_module {
        Some(module) => platform.common_name(module) == CHAPS_MODULE_NAME.as_bytes(),
        None => false,
    }
}

/// `IsSlotProvidedByChaps(slot)`: true when the module of `slot` is the Chaps
/// module. A null slot gives false.
pub fn is_slot_provided_by_chaps<P: ChapsPlatform>(platform: &P, slot: Option<&P::Slot>) -> bool {
    match slot {
        Some(slot) => is_chaps_module(platform, platform.module_of_slot(slot)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake platform that records the calls. Modules are their common
    /// names, and slots name the module they belong to.
    #[derive(Default)]
    struct FakePlatform {
        component: bool,
        calls: Vec<String>,
        update_fails: bool,
        loads_fail: bool,
        slot_found: bool,
    }

    impl ChapsPlatform for FakePlatform {
        type Module = String;
        type Slot = String;
        type Handle = u32;

        fn component_build(&self) -> bool {
            self.component
        }

        fn dlopen_chaps_deepbind(&mut self) -> Option<u32> {
            self.calls.push("dlopen".to_string());
            Some(7)
        }

        fn dlclose(&mut self, handle: u32) {
            self.calls.push(format!("dlclose {handle}"));
        }

        fn load_nss_module(&mut self, name: &str, path: &str, params: &str) -> Option<String> {
            self.calls.push(format!("load {name} {path} {params}"));
            (!self.loads_fail).then(|| name.to_string())
        }

        fn update_slot_list(&mut self, module: &String) -> Result<(), i32> {
            self.calls.push(format!("update {module}"));
            if self.update_fails {
                Err(-8190)
            } else {
                Ok(())
            }
        }

        fn lookup_slot(&mut self, module: &String, slot_id: u64) -> Option<String> {
            self.calls.push(format!("lookup {module} {slot_id}"));
            self.slot_found.then(|| format!("slot {slot_id}"))
        }

        fn common_name<'m>(&self, module: &'m String) -> &'m [u8] {
            module.as_bytes()
        }

        fn module_of_slot<'s>(&self, slot: &'s String) -> Option<&'s String> {
            // A fake slot belongs to the module that has its name.
            Some(slot)
        }
    }

    #[test]
    fn load_chaps_uses_the_chaps_name_path_and_params() {
        let mut platform = FakePlatform::default();
        let module = load_chaps(&mut platform);
        assert_eq!(module.as_deref(), Some("Chaps"));
        assert_eq!(
            platform.calls,
            vec![format!("load Chaps libchaps.so {CHAPS_MODULE_PARAMS}")]
        );
    }

    #[test]
    fn load_chaps_failure_gives_none() {
        let mut platform = FakePlatform {
            loads_fail: true,
            ..Default::default()
        };
        assert_eq!(load_chaps(&mut platform), None);
    }

    #[test]
    fn component_build_preloads_chaps_around_the_load() {
        let mut platform = FakePlatform {
            component: true,
            ..Default::default()
        };
        assert!(load_chaps(&mut platform).is_some());
        assert_eq!(
            platform.calls,
            vec![
                "dlopen".to_string(),
                format!("load Chaps libchaps.so {CHAPS_MODULE_PARAMS}"),
                "dlclose 7".to_string(),
            ]
        );
    }

    #[test]
    fn get_chaps_slot_updates_then_looks_up() {
        let mut platform = FakePlatform {
            slot_found: true,
            ..Default::default()
        };
        let module = "Chaps".to_string();
        assert_eq!(
            get_chaps_slot(&mut platform, &module, 3).as_deref(),
            Some("slot 3")
        );
        assert_eq!(platform.calls, vec!["update Chaps", "lookup Chaps 3"]);
    }

    #[test]
    fn get_chaps_slot_continues_after_failed_update() {
        let mut platform = FakePlatform {
            update_fails: true,
            ..Default::default()
        };
        let module = "Chaps".to_string();
        assert_eq!(get_chaps_slot(&mut platform, &module, 3), None);
        assert_eq!(platform.calls, vec!["update Chaps", "lookup Chaps 3"]);
    }

    #[test]
    fn is_chaps_module_compares_the_common_name() {
        let platform = FakePlatform::default();
        let chaps = "Chaps".to_string();
        let other = "Other".to_string();
        assert!(is_chaps_module(&platform, Some(&chaps)));
        assert!(!is_chaps_module(&platform, Some(&other)));
        assert!(!is_chaps_module(&platform, None));
        // A name that starts with the Chaps name is not the module.
        assert!(!is_chaps_module(&platform, Some(&"Chaps2".to_string())));
    }

    #[test]
    fn is_slot_provided_by_chaps_checks_the_slot_module() {
        let platform = FakePlatform::default();
        assert!(!is_slot_provided_by_chaps(&platform, None));
        let chaps_slot = "Chaps".to_string();
        let other_slot = "Other".to_string();
        assert!(is_slot_provided_by_chaps(&platform, Some(&chaps_slot)));
        assert!(!is_slot_provided_by_chaps(&platform, Some(&other_slot)));
    }
}
