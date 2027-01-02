// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/input_method_manager/input_method_prefs.{h,cc}`.

use std::collections::BTreeSet;

use ash_constants_s2::ash_pref_names::{
    LANGUAGE_CURRENT_INPUT_METHOD, LANGUAGE_ENABLED_IMES, LANGUAGE_PREVIOUS_INPUT_METHOD,
};
use chromium_base::strings::trim_ascii_whitespace;
use components_prefs_s2::pref_service::PrefService;
use ui_base_s4::input_method_descriptor::InputMethodDescriptor;
use ui_display_s1::extension_ime_util::is_arc_ime;

/// The string preferences that `InputMethodPrefs` reads and writes. The C++
/// uses a `PrefService`, which implements this trait.
pub trait StringPrefs {
    /// `PrefService::GetString(path)`.
    fn get_string(&self, path: &str) -> String;
    /// `PrefService::SetString(path, value)`.
    fn set_string(&self, path: &str, value: &str);
}

impl StringPrefs for PrefService {
    fn get_string(&self, path: &str) -> String {
        PrefService::get_string(self, path)
    }

    fn set_string(&self, path: &str, value: &str) {
        PrefService::set_string(self, path, value);
    }
}

/// `arc::InputMethodPrefs`: keeps the enabled ARC input methods in the
/// language prefs.
pub struct InputMethodPrefs<'a> {
    /// `prefs_`: the user's prefs. They must outlive this object.
    prefs: &'a dyn StringPrefs,
}

/// `SplitImeList`: splits on commas, trims each entry and drops empty ones.
fn split_ime_list(ime_ids: &str) -> Vec<String> {
    ime_ids
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

impl<'a> InputMethodPrefs<'a> {
    /// `InputMethodPrefs(prefs)`.
    #[must_use]
    pub fn new(prefs: &'a dyn StringPrefs) -> Self {
        Self { prefs }
    }

    /// `UpdateEnabledImes`: replaces the ARC input methods of the enabled list
    /// with `enabled_arc_imes`, keeping the others in their order.
    pub fn update_enabled_imes(&self, enabled_arc_imes: &[InputMethodDescriptor]) {
        let mut enabled_ime_list = split_ime_list(&self.prefs.get_string(LANGUAGE_ENABLED_IMES));
        enabled_ime_list.retain(|id| !is_arc_ime(id));
        for descriptor in enabled_arc_imes {
            enabled_ime_list.push(descriptor.id().to_string());
        }
        self.set_enabled_imes(&enabled_ime_list);
    }

    /// `DisableIme`: removes `ime_id` from the enabled list. Does nothing if
    /// it is not enabled.
    pub fn disable_ime(&self, ime_id: &str) {
        let mut enabled_ime_list = split_ime_list(&self.prefs.get_string(LANGUAGE_ENABLED_IMES));
        let before = enabled_ime_list.len();
        enabled_ime_list.retain(|id| id != ime_id);
        if enabled_ime_list.len() == before {
            return;
        }
        self.set_enabled_imes(&enabled_ime_list);
    }

    /// `GetEnabledImes`: the IMEs of the enabled list.
    #[must_use]
    pub fn get_enabled_imes(&self) -> BTreeSet<String> {
        split_ime_list(&self.prefs.get_string(LANGUAGE_ENABLED_IMES))
            .into_iter()
            .collect()
    }

    /// `SetEnabledImes`: stores the list, and clears the current and previous
    /// input methods when they are ARC IMEs that are no longer enabled.
    fn set_enabled_imes(&self, enabled_ime_list: &[String]) {
        self.prefs
            .set_string(LANGUAGE_ENABLED_IMES, &enabled_ime_list.join(","));

        let current_ime = self.prefs.get_string(LANGUAGE_CURRENT_INPUT_METHOD);
        if is_arc_ime(&current_ime) && !enabled_ime_list.contains(&current_ime) {
            self.prefs.set_string(LANGUAGE_CURRENT_INPUT_METHOD, "");
        }

        let previous_ime = self.prefs.get_string(LANGUAGE_PREVIOUS_INPUT_METHOD);
        if is_arc_ime(&previous_ime) && !enabled_ime_list.contains(&previous_ime) {
            self.prefs.set_string(LANGUAGE_PREVIOUS_INPUT_METHOD, "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s13::id_util::generate_id;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use ui_display_s1::extension_ime_util::{
        get_arc_input_method_id, get_component_input_method_id,
    };
    use url_parse_s1::gurl;

    /// A string preference store kept in memory.
    #[derive(Default)]
    struct FakePrefs {
        values: RefCell<HashMap<String, String>>,
    }

    impl FakePrefs {
        fn get(&self, path: &str) -> String {
            self.get_string(path)
        }
    }

    impl StringPrefs for FakePrefs {
        fn get_string(&self, path: &str) -> String {
            self.values.borrow().get(path).cloned().unwrap_or_default()
        }

        fn set_string(&self, path: &str, value: &str) {
            self.values
                .borrow_mut()
                .insert(path.to_string(), value.to_string());
        }
    }

    fn descriptor(id: &str) -> InputMethodDescriptor {
        InputMethodDescriptor::new(id, "", "", "", &[], false, gurl(""), gurl(""), None)
    }

    fn id_of(seed: &str) -> String {
        generate_id(&ReferencePrimitives, seed.as_bytes())
    }

    #[test]
    fn constructor() {
        let prefs = FakePrefs::default();
        let _input_method_prefs = InputMethodPrefs::new(&prefs);
    }

    #[test]
    fn get_enabled_imes() {
        let component_extension_ime_id =
            get_component_input_method_id(&id_of("test.component.extension.ime"), "us");
        let arc_ime_id = get_arc_input_method_id(&id_of("test.arc.ime"), "us");
        let prefs = FakePrefs::default();
        prefs.set_string(
            LANGUAGE_ENABLED_IMES,
            &format!("{component_extension_ime_id},{arc_ime_id}"),
        );
        let input_method_prefs = InputMethodPrefs::new(&prefs);
        let imes = input_method_prefs.get_enabled_imes();
        assert_eq!(imes.len(), 2);
        assert!(imes.contains(&component_extension_ime_id));
        assert!(imes.contains(&arc_ime_id));
    }

    #[test]
    fn update_enabled_imes() {
        let component_extension_ime_id =
            get_component_input_method_id(&id_of("test.component.extension.ime"), "us");
        let arc_ime_id1 = get_arc_input_method_id(&id_of("test.arc.ime"), "us");
        let arc_ime_id2 = get_arc_input_method_id(&id_of("test.arc.ime2"), "us");
        let prefs = FakePrefs::default();
        // Enabled one component extension IME.
        prefs.set_string(LANGUAGE_ENABLED_IMES, &component_extension_ime_id);
        let input_method_prefs = InputMethodPrefs::new(&prefs);
        let descriptor1 = descriptor(&arc_ime_id1);
        let descriptor2 = descriptor(&arc_ime_id2);
        {
            input_method_prefs.update_enabled_imes(std::slice::from_ref(&descriptor1));
            let imes = input_method_prefs.get_enabled_imes();
            assert_eq!(imes.len(), 2);
            assert!(imes.contains(&component_extension_ime_id));
            assert!(imes.contains(&arc_ime_id1));
        }
        // Enable both IMEs and set current/previous IME.
        input_method_prefs.update_enabled_imes(&[descriptor1.clone(), descriptor2.clone()]);
        prefs.set_string(LANGUAGE_CURRENT_INPUT_METHOD, &arc_ime_id1);
        prefs.set_string(LANGUAGE_PREVIOUS_INPUT_METHOD, &arc_ime_id2);
        {
            let imes = input_method_prefs.get_enabled_imes();
            assert_eq!(imes.len(), 3);
            assert!(imes.contains(&component_extension_ime_id));
            assert!(imes.contains(&arc_ime_id1));
            assert!(imes.contains(&arc_ime_id2));
        }
        // Disable both ARC IMEs. It should reset current/previous IMEs.
        {
            input_method_prefs.update_enabled_imes(&[]);
            let imes = input_method_prefs.get_enabled_imes();
            assert_eq!(imes.len(), 1);
            assert!(imes.contains(&component_extension_ime_id));
            assert_eq!(prefs.get(LANGUAGE_CURRENT_INPUT_METHOD), "");
            assert_eq!(prefs.get(LANGUAGE_PREVIOUS_INPUT_METHOD), "");
        }
    }

    #[test]
    fn disable_ime() {
        let component_extension_ime_id =
            get_component_input_method_id(&id_of("test.component.extension.ime"), "us");
        let arc_ime_id1 = get_arc_input_method_id(&id_of("test.arc.ime"), "us");
        let arc_ime_id2 = get_arc_input_method_id(&id_of("test.arc.ime2"), "us");
        let prefs = FakePrefs::default();
        prefs.set_string(
            LANGUAGE_ENABLED_IMES,
            &format!("{component_extension_ime_id},{arc_ime_id1},{arc_ime_id2}"),
        );
        prefs.set_string(LANGUAGE_CURRENT_INPUT_METHOD, &arc_ime_id1);
        prefs.set_string(LANGUAGE_PREVIOUS_INPUT_METHOD, &arc_ime_id2);
        let input_method_prefs = InputMethodPrefs::new(&prefs);

        // Disabling a not-enabled IME is no-op.
        input_method_prefs.disable_ime(&get_arc_input_method_id(&id_of("unknown"), "us"));
        assert_eq!(input_method_prefs.get_enabled_imes().len(), 3);

        // Disabling one ARC IME keeps the others in the same order.
        input_method_prefs.disable_ime(&arc_ime_id1);
        assert_eq!(
            prefs.get(LANGUAGE_ENABLED_IMES),
            format!("{component_extension_ime_id},{arc_ime_id2}")
        );
        // The current IME is reset since it's disabled.
        assert_eq!(prefs.get(LANGUAGE_CURRENT_INPUT_METHOD), "");
        assert_eq!(prefs.get(LANGUAGE_PREVIOUS_INPUT_METHOD), arc_ime_id2);
    }

    #[test]
    fn split_ime_list_trims_and_skips_empty_entries() {
        assert_eq!(
            split_ime_list(" a , ,b,,c "),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        assert!(split_ime_list("").is_empty());
    }
}
