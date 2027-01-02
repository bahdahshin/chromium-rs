// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/importer/pstore_declarations.h`.
//!
//! The header declares the COM interfaces `IEnumPStoreItems` and `IPStore` of
//! `pstore.h`, the typedefs `PST_KEY` and `PST_ACCESSMODE`, and the constant
//! `PST_E_OK`. The interfaces are pure virtual classes, so they are traits here.
//!
//! The structs `PST_PROVIDERINFO`, `PST_TYPEINFO`, `PST_ACCESSRULESET` and
//! `PST_PROMPTINFO` are defined in `pstore.h`, which is not in the source tree.
//! They are associated types of [`IPStore`], for the OS layer to supply. The
//! enumerator `IEnumPStoreTypes` is forward-declared only, and it is an
//! associated type too. `GUID` is the 16 bytes of the structure, and the
//! fields are not read here. `IUnknown` is the ownership of `Rc`: its
//! `AddRef`, `Release` and `QueryInterface` are not ported.
//!
//! The `IID_IPStore` and `IID_IEnumPStoreItems` values are declared in the
//! header, but defined outside it, and the values are not in the source tree.
//! They are not ported.

use std::rc::Rc;

/// `HRESULT`: a signed 32-bit status. `S_OK` is 0.
pub type Hresult = i32;

/// `GUID`: the 16 bytes of the structure. The OS layer interprets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Guid(pub [u8; 16]);

/// `PST_KEY`: `typedef DWORD PST_KEY`.
pub type PstKey = u32;

/// `PST_ACCESSMODE`: `typedef DWORD PST_ACCESSMODE`.
pub type PstAccessMode = u32;

/// `PST_E_OK`: `_HRESULT_TYPEDEF_(0x00000000L)`.
pub const PST_E_OK: i32 = 0;

/// `IEnumPStoreItems`: an enumerator of item names. The names are `LPWSTR`,
/// which are `Vec<u16>` here. `Next` returns the names it fetched, and
/// `pceltFetched` is their count.
pub trait IEnumPStoreItems {
    /// `Next(celt, rgelt, pceltFetched)`.
    fn next(&self, celt: u32) -> (Hresult, Vec<Vec<u16>>);
    /// `Skip(celt)`.
    fn skip(&self, celt: u32) -> Hresult;
    /// `Reset()`.
    fn reset(&self) -> Hresult;
    /// `Clone(ppenum)`. The new enumerator is `None` if the call failed.
    fn clone_enum(&self) -> (Hresult, Option<Rc<dyn IEnumPStoreItems>>);
}

/// `IPStore`: the protected store of the operating system.
///
/// The methods take `&self`: the COM object keeps its own state. The `PST_*`
/// structs are the associated types. A `PST_PROMPTINFO*` that may be null is
/// an `Option`, and the other pointers are references. The output pointers
/// (`ppProperties`, `ppbData`, `ppInfo`, `ppRules`, `ppenum`) are returned, and
/// the `pcb` outputs are the length of the returned buffer.
pub trait IPStore {
    /// `PST_PROVIDERINFO`, from `pstore.h`.
    type ProviderInfo;
    /// `PST_TYPEINFO`, from `pstore.h`.
    type TypeInfo;
    /// `PST_ACCESSRULESET`, from `pstore.h`.
    type AccessRuleSet;
    /// `PST_PROMPTINFO`, from `pstore.h`.
    type PromptInfo;
    /// `IEnumPStoreTypes`, forward-declared in the header only.
    type EnumPStoreTypes;

    /// `GetInfo(ppProperties)`.
    fn get_info(&self) -> (Hresult, Option<Self::ProviderInfo>);
    /// `GetProvParam(dwParam, pcbData, ppbData, dwFlags)`.
    fn get_prov_param(&self, param: u32, flags: u32) -> (Hresult, Vec<u8>);
    /// `SetProvParam(dwParam, cbData, pbData, dwFlags)`.
    fn set_prov_param(&self, param: u32, data: &[u8], flags: u32) -> Hresult;
    /// `CreateType(Key, pType, pInfo, dwFlags)`.
    fn create_type(&self, key: PstKey, ty: &Guid, info: &mut Self::TypeInfo, flags: u32)
        -> Hresult;
    /// `GetTypeInfo(Key, pType, ppInfo, dwFlags)`.
    fn get_type_info(
        &self,
        key: PstKey,
        ty: &Guid,
        flags: u32,
    ) -> (Hresult, Option<Self::TypeInfo>);
    /// `DeleteType(Key, pType, dwFlags)`.
    fn delete_type(&self, key: PstKey, ty: &Guid, flags: u32) -> Hresult;
    /// `CreateSubtype(Key, pType, pSubtype, pInfo, pRules, dwFlags)`.
    fn create_subtype(
        &self,
        key: PstKey,
        ty: &Guid,
        subtype: &Guid,
        info: &mut Self::TypeInfo,
        rules: &mut Self::AccessRuleSet,
        flags: u32,
    ) -> Hresult;
    /// `GetSubtypeInfo(Key, pType, pSubtype, ppInfo, dwFlags)`.
    fn get_subtype_info(
        &self,
        key: PstKey,
        ty: &Guid,
        subtype: &Guid,
        flags: u32,
    ) -> (Hresult, Option<Self::TypeInfo>);
    /// `DeleteSubtype(Key, pType, pSubtype, dwFlags)`.
    fn delete_subtype(&self, key: PstKey, ty: &Guid, subtype: &Guid, flags: u32) -> Hresult;
    /// `ReadAccessRuleset(Key, pType, pSubtype, ppRules, dwFlags)`.
    fn read_access_ruleset(
        &self,
        key: PstKey,
        ty: &Guid,
        subtype: &Guid,
        flags: u32,
    ) -> (Hresult, Option<Self::AccessRuleSet>);
    /// `WriteAccessRuleset(Key, pType, pSubtype, pRules, dwFlags)`.
    fn write_access_ruleset(
        &self,
        key: PstKey,
        ty: &Guid,
        subtype: &Guid,
        rules: &mut Self::AccessRuleSet,
        flags: u32,
    ) -> Hresult;
    /// `EnumTypes(Key, dwFlags, ppenum)`.
    fn enum_types(&self, key: PstKey, flags: u32) -> (Hresult, Option<Self::EnumPStoreTypes>);
    /// `EnumSubtypes(Key, pType, dwFlags, ppenum)`.
    fn enum_subtypes(
        &self,
        key: PstKey,
        ty: &Guid,
        flags: u32,
    ) -> (Hresult, Option<Self::EnumPStoreTypes>);
    /// `DeleteItem(Key, pItemType, pItemSubtype, szItemName, pPromptInfo, dwFlags)`.
    fn delete_item(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        item_name: &[u16],
        prompt: Option<&mut Self::PromptInfo>,
        flags: u32,
    ) -> Hresult;
    /// `ReadItem(Key, pItemType, pItemSubtype, szItemName, pcbData, ppbData,
    /// pPromptInfo, dwFlags)`. Returns the data read.
    fn read_item(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        item_name: &[u16],
        prompt: Option<&mut Self::PromptInfo>,
        flags: u32,
    ) -> (Hresult, Vec<u8>);
    /// `WriteItem(Key, pItemType, pItemSubtype, szItemName, cbData, pbData,
    /// pPromptInfo, dwDefaultConfirmationStyle, dwFlags)`.
    #[allow(clippy::too_many_arguments)]
    fn write_item(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        item_name: &[u16],
        data: &[u8],
        prompt: Option<&mut Self::PromptInfo>,
        default_confirmation_style: u32,
        flags: u32,
    ) -> Hresult;
    /// `OpenItem(Key, pItemType, pItemSubtype, szItemName, ModeFlags,
    /// pPromptInfo, dwFlags)`.
    #[allow(clippy::too_many_arguments)]
    fn open_item(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        item_name: &[u16],
        mode_flags: PstAccessMode,
        prompt: Option<&mut Self::PromptInfo>,
        flags: u32,
    ) -> Hresult;
    /// `CloseItem(Key, pItemType, pItemSubtype, szItemName, dwFlags)`.
    fn close_item(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        item_name: &[u16],
        flags: u32,
    ) -> Hresult;
    /// `EnumItems(Key, pItemType, pItemSubtype, dwFlags, ppenum)`.
    fn enum_items(
        &self,
        key: PstKey,
        item_type: &Guid,
        item_subtype: &Guid,
        flags: u32,
    ) -> (Hresult, Option<Rc<dyn IEnumPStoreItems>>);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_code_is_zero() {
        assert_eq!(PST_E_OK, 0);
    }

    #[test]
    fn key_and_access_mode_are_32_bit_words() {
        assert_eq!(std::mem::size_of::<PstKey>(), 4);
        assert_eq!(std::mem::size_of::<PstAccessMode>(), 4);
        assert_eq!(PstKey::MAX, u32::MAX);
    }

    #[test]
    fn guid_is_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<Guid>(), 16);
    }

    /// An enumerator of names, for the trait. It returns the names in order,
    /// `celt` at a time, and `Reset` starts again.
    struct FakeEnum {
        names: Vec<Vec<u16>>,
        position: std::cell::Cell<usize>,
    }

    impl IEnumPStoreItems for FakeEnum {
        fn next(&self, celt: u32) -> (Hresult, Vec<Vec<u16>>) {
            let start = self.position.get();
            let end = (start + celt as usize).min(self.names.len());
            self.position.set(end);
            let fetched = self.names[start..end].to_vec();
            let hr = if fetched.len() == celt as usize {
                PST_E_OK
            } else {
                1
            };
            (hr, fetched)
        }
        fn skip(&self, celt: u32) -> Hresult {
            let end = (self.position.get() + celt as usize).min(self.names.len());
            self.position.set(end);
            if end == self.names.len() {
                1
            } else {
                PST_E_OK
            }
        }
        fn reset(&self) -> Hresult {
            self.position.set(0);
            PST_E_OK
        }
        fn clone_enum(&self) -> (Hresult, Option<Rc<dyn IEnumPStoreItems>>) {
            (
                PST_E_OK,
                Some(Rc::new(FakeEnum {
                    names: self.names.clone(),
                    position: std::cell::Cell::new(self.position.get()),
                })),
            )
        }
    }

    #[test]
    fn enumerator_next_skip_reset_and_clone() {
        let names: Vec<Vec<u16>> = ["a", "bb", "ccc"]
            .iter()
            .map(|name| name.encode_utf16().collect())
            .collect();
        let enumerator = FakeEnum {
            names: names.clone(),
            position: std::cell::Cell::new(0),
        };
        let (hr, first) = enumerator.next(2);
        assert_eq!(hr, PST_E_OK);
        assert_eq!(first, names[..2].to_vec());
        assert_eq!(enumerator.skip(1), 1);
        let (hr, rest) = enumerator.next(1);
        assert_eq!(hr, 1);
        assert!(rest.is_empty());
        assert_eq!(enumerator.reset(), PST_E_OK);
        let (_, clone) = enumerator.clone_enum();
        let clone = clone.expect("a clone");
        let (_, again) = clone.next(3);
        assert_eq!(again, names);
    }

    #[test]
    fn guid_equality_is_bytewise() {
        let a = Guid([1; 16]);
        let mut b = Guid([1; 16]);
        assert_eq!(a, b);
        b.0[15] = 2;
        assert_ne!(a, b);
    }
}
