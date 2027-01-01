// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/arc_app_scoped_pref_update.{h,cc}`.
//!
//! `Get()` and `operator->` are [`ArcAppScopedPrefUpdate::get`]. The C++ returns
//! a reference that lives as long as the update. The Rust version passes the
//! dictionary to a closure, because the update of `components-prefs-s2` works
//! the same way.

use chromium_base::value::{Dict, Value};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;

/// `ArcAppScopedPrefUpdate`: updates the dictionary of one ARC app or package
/// in a dictionary pref.
///
/// - `path` is `arc.apps` to update ARC apps, with `id` as the app id.
/// - `path` is `arc.apps.default` to update the default apps, with `id` as the
///   app id.
/// - `path` is `arc.packages`, with `id` as the package name.
pub struct ArcAppScopedPrefUpdate<'a> {
    id: String,
    pref_update: ScopedDictPrefUpdate<'a>,
}

impl<'a> ArcAppScopedPrefUpdate<'a> {
    /// `ArcAppScopedPrefUpdate(PrefService* service, const std::string& id,
    /// const std::string& path)`.
    pub fn new(service: &'a PrefService, id: &str, path: &str) -> Self {
        Self {
            id: id.to_string(),
            pref_update: ScopedDictPrefUpdate::new(service, path),
        }
    }

    /// `Get()`, and `operator->` as `get` too: runs `f` on the dictionary of
    /// `id`, which is created if it is missing.
    ///
    /// `EnsureDict` keeps an existing dictionary. If the value under `id` is not
    /// a dictionary, it is replaced with an empty one, as in C++.
    pub fn get<R>(&mut self, f: impl FnOnce(&mut Dict) -> R) -> R {
        let id = self.id.as_str();
        self.pref_update.get(|dict| {
            let entry = dict
                .entry(id.to_string())
                .or_insert_with(|| Value::Dict(Dict::new()));
            if !matches!(entry, Value::Dict(_)) {
                *entry = Value::Dict(Dict::new());
            }
            match entry.as_dict_mut() {
                Some(app) => f(app),
                None => unreachable!("the entry was just made a dictionary"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::rc::Rc;

    fn make_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        // The dictionary prefs of the tests are registered, as the C++ tests do.
        for path in ["arc.apps", "arc.packages"] {
            registry.register_preference(
                path,
                Value::Dict(Dict::new()),
                0,
                RegisteredPrefType::Other,
            );
        }
        let mut factory = PrefServiceFactory::default();
        // The file is never read or written: the task queue never runs.
        factory.set_user_prefs_file(
            std::env::temp_dir()
                .join("missing-prefs-directory-for-tests")
                .join("prefs.json"),
            chromium_base::task::TaskQueue::default(),
        );
        factory.create(registry)
    }

    #[test]
    fn get_creates_the_dictionary_of_the_id() {
        let service = make_service();
        {
            let mut update = ArcAppScopedPrefUpdate::new(&service, "app.one", "arc.apps");
            update.get(|app| {
                app.insert("name".to_string(), Value::String("One".to_string()));
            });
        }
        let apps = service.get_dict("arc.apps");
        let app = apps.get("app.one").and_then(Value::as_dict);
        assert_eq!(
            app.and_then(|dict| dict.get("name")),
            Some(&Value::String("One".to_string()))
        );
    }

    #[test]
    fn a_non_dictionary_entry_is_replaced_by_a_dictionary() {
        let service = make_service();
        let mut packages = Dict::new();
        packages.insert("pkg".to_string(), Value::Int(1));
        service.set_dict("arc.packages", packages);
        {
            let mut update = ArcAppScopedPrefUpdate::new(&service, "pkg", "arc.packages");
            update.get(|pkg| assert!(pkg.is_empty()));
        }
        let packages = service.get_dict("arc.packages");
        assert_eq!(packages.get("pkg"), Some(&Value::Dict(Dict::new())));
    }
}
