// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_loader.h` and
//! `icon_loader.cc`.

use crate::icon_types::{IconKey, IconType, LoadIconCallback, UpdateVersion};

/// An RAII object that, when dropped, runs its closure. It is advisory: the
/// loader may keep cache entries for a shorter or longer time.
///
/// Releasers form a list. Dropping the head drops the rest of the list, after
/// the head's closure has run.
pub struct Releaser {
    next: Option<Box<Releaser>>,
    closure: Option<Box<dyn FnOnce()>>,
}

impl Releaser {
    /// `Releaser(std::unique_ptr<Releaser> next, base::OnceClosure closure)`.
    pub fn new(next: Option<Box<Releaser>>, closure: Box<dyn FnOnce()>) -> Self {
        Self {
            next,
            closure: Some(closure),
        }
    }
}

impl Drop for Releaser {
    fn drop(&mut self) {
        // The closure runs first, then the rest of the list is dropped.
        if let Some(closure) = self.closure.take() {
            closure();
        }
        drop(self.next.take());
    }
}

/// `IconLoader::Key`: the arguments of `LoadIconFromIconKey`, with the
/// `IconKey` flattened. The fields are in the order of the C++ `operator<`,
/// which the derived ordering follows.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IconLoaderKey {
    /// The timeline (the version of the icon), or `INVALID_VERSION`.
    pub timeline: i32,
    pub resource_id: i32,
    pub icon_effects: u32,
    pub icon_type: IconType,
    pub size_hint_in_dip: i32,
    pub allow_placeholder_icon: bool,
    /// The app id, or the shortcut id.
    pub id: String,
}

impl IconLoaderKey {
    /// `IconLoader::Key::Key`.
    pub fn new(
        id: &str,
        icon_key: &IconKey,
        icon_type: IconType,
        size_hint_in_dip: i32,
        allow_placeholder_icon: bool,
    ) -> Self {
        let timeline = match icon_key.update_version {
            UpdateVersion::Int(version) => version,
            UpdateVersion::Bool(_) => IconKey::INVALID_VERSION,
        };
        Self {
            timeline,
            resource_id: icon_key.resource_id,
            icon_effects: icon_key.icon_effects,
            icon_type,
            size_hint_in_dip,
            allow_placeholder_icon,
            id: id.to_owned(),
        }
    }
}

/// Something that loads App Service icons, either directly or by wrapping
/// another loader.
pub trait IconLoader {
    /// Looks up the `IconKey` of `id` (an app id or a shortcut id). The
    /// default returns a default key, which helps test code.
    fn get_icon_key(&self, _id: &str) -> Option<IconKey> {
        Some(IconKey::new())
    }

    /// Loads the icon for `icon_key`. Returns `None` when the loader does not
    /// track when the caller stops using the icon. `callback` may run
    /// synchronously if the result is quick.
    fn load_icon_from_icon_key(
        &self,
        id: &str,
        icon_key: &IconKey,
        icon_type: IconType,
        size_hint_in_dip: i32,
        allow_placeholder_icon: bool,
        callback: LoadIconCallback,
    ) -> Option<Box<Releaser>>;

    /// Calls `load_icon_from_icon_key` with `get_icon_key(id)`. When there is
    /// no key, `callback` gets an empty `IconValue` and `None` is returned.
    fn load_icon(
        &self,
        id: &str,
        icon_type: IconType,
        size_hint_in_dip: i32,
        allow_placeholder_icon: bool,
        callback: LoadIconCallback,
    ) -> Option<Box<Releaser>> {
        match self.get_icon_key(id) {
            None => {
                callback(Box::default());
                None
            }
            Some(icon_key) => self.load_icon_from_icon_key(
                id,
                &icon_key,
                icon_type,
                size_hint_in_dip,
                allow_placeholder_icon,
                callback,
            ),
        }
    }
}
