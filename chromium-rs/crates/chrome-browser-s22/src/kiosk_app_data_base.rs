// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_app_data_base.{h,cc}`.
//!
//! The data of one kiosk app that is kept in Local State: its name, and the
//! path of its cached icon. The icon is decoded with
//! [`KioskAppIconLoader`].
//!
//! The C++ protected members become public methods, since Rust has no derived
//! class that uses them here. `CHECK_CURRENTLY_ON(UI)` is not ported: the
//! object holds `Rc` values and is not `Send`, so it stays on its thread.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, set_by_dotted_path,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_user_manager_s1::account_id::AccountId;
use ui_gfx_codec_s1::png_codec::PngCodec;
use ui_gfx_codec_s1::skia::{SkBitmap, SkiaCodecs};
use ui_gfx_s1::image_skia::ImageSkia;

use crate::background::post_task;
use crate::kiosk_app_icon_loader::KioskAppIconLoader;

/// `kKeyName`: the key of the name of the app.
const K_KEY_NAME: &str = "name";

/// `kKeyIcon`: the key of the path of the icon.
const K_KEY_ICON: &str = "icon";

/// `kIconFileExtension`.
const K_ICON_FILE_EXTENSION: &str = ".png";

/// The callback of [`KioskAppDataBase::decode_icon`].
pub type DecodeIconCallback = Box<dyn FnOnce(Option<ImageSkia>)>;

/// The loader of the current [`KioskAppDataBase::decode_icon`] request. It is
/// shared with the reply, which takes it out when the icon is decoded.
type IconLoaderSlot = Rc<RefCell<Option<KioskAppIconLoader>>>;

/// `SaveIconToLocalOnBlockingPool`: writes `image_data` to `icon_path`, and
/// creates its directory if needed. Runs on a background thread. The errors
/// are only logged in C++, and they are ignored here.
fn save_icon_to_local(icon_path: PathBuf, image_data: Vec<u8>) {
    if let Some(dir) = icon_path.parent() {
        if !dir.exists() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    let _ = std::fs::write(icon_path, image_data);
}

/// `RemoveDictionaryPath`: removes the entry at the dotted `path`. Only the entry
/// is removed: a dictionary that becomes empty stays. A path whose parent is not
/// a dictionary removes nothing.
fn remove_dictionary_path(dict: &mut Dict, path: &str) {
    let (parent, key) = match path.rfind('.') {
        Some(position) => {
            let parent = &path[..position];
            let Some(Value::Dict(inner)) = find_by_dotted_path_mut(dict, parent) else {
                return;
            };
            (inner, &path[position + 1..])
        }
        None => (dict, path),
    };
    parent.remove(key);
}

/// The path of the icon file: `app_id` with the `.png` extension, in `cache_dir`.
/// This is `cache_dir.AppendASCII(app_id).AddExtension(".png")`. The extension
/// starts with a dot, so no separator is added, even after a dot in `app_id`.
fn icon_path_for(cache_dir: &Path, app_id: &str) -> PathBuf {
    let path = cache_dir.join(app_id);
    let Some(base) = path.file_name() else {
        return PathBuf::new();
    };
    if base == "." || base == ".." {
        return PathBuf::new();
    }
    let mut name = base.to_os_string();
    name.push(K_ICON_FILE_EXTENSION);
    path.with_file_name(name)
}

/// Data of one kiosk app, kept in Local State.
pub struct KioskAppDataBase<'a> {
    /// `local_state_`: it must outlive this object.
    local_state: &'a PrefService,
    /// `dictionary_name_`: the dictionary of the kiosk apps in Local State.
    dictionary_name: String,
    /// `app_id_`.
    app_id: String,
    /// `account_id_`.
    account_id: AccountId,
    /// `name_`.
    name: String,
    /// `icon_`.
    icon: ImageSkia,
    /// `icon_path_`: the path of the cached icon. Empty if there is none.
    icon_path: PathBuf,
    /// `kiosk_app_icon_loader_`: only while a [`Self::decode_icon`] request is
    /// processing.
    kiosk_app_icon_loader: IconLoaderSlot,
}

impl<'a> KioskAppDataBase<'a> {
    /// `kKeyApps`: the key of the dictionary of the apps.
    pub const K_KEY_APPS: &'static str = "apps";

    /// `KioskAppDataBase(local_state, dictionary_name, app_id, account_id)`.
    pub fn new(
        local_state: &'a PrefService,
        dictionary_name: &str,
        app_id: &str,
        account_id: AccountId,
    ) -> Self {
        Self {
            local_state,
            dictionary_name: dictionary_name.to_owned(),
            app_id: app_id.to_owned(),
            account_id,
            name: String::new(),
            icon: ImageSkia::default(),
            icon_path: PathBuf::new(),
            kiosk_app_icon_loader: Rc::new(RefCell::new(None)),
        }
    }

    /// `dictionary_name()`: the dictionary of Local State.
    pub fn dictionary_name(&self) -> &str {
        &self.dictionary_name
    }

    /// `app_id()`.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// `account_id()`.
    pub fn account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `icon()`.
    pub fn icon(&self) -> &ImageSkia {
        &self.icon
    }

    /// `SaveToDictionary(dict_update)`: saves the name and the icon path under
    /// `apps.<app_id>`. An icon path that is not UTF-8 is not saved, since a
    /// dictionary value is text.
    pub fn save_to_dictionary(&self, dict_update: &mut ScopedDictPrefUpdate<'_>) {
        let app_key = format!("{}.{}", Self::K_KEY_APPS, self.app_id);
        let name_key = format!("{app_key}.{K_KEY_NAME}");
        let icon_path_key = format!("{app_key}.{K_KEY_ICON}");
        let name = self.name.clone();
        let icon_path = self.icon_path.to_str().map(str::to_owned);
        dict_update.get(|dict| {
            set_by_dotted_path(dict, &name_key, Value::String(name));
            if let Some(icon_path) = icon_path {
                set_by_dotted_path(dict, &icon_path_key, Value::String(icon_path));
            }
        });
    }

    /// `SaveIconToDictionary(dict_update)`: saves only the icon path.
    pub fn save_icon_to_dictionary(&self, dict_update: &mut ScopedDictPrefUpdate<'_>) {
        let app_key = format!("{}.{}", Self::K_KEY_APPS, self.app_id);
        let icon_path_key = format!("{app_key}.{K_KEY_ICON}");
        let icon_path = self.icon_path.to_str().map(str::to_owned);
        dict_update.get(|dict| {
            if let Some(icon_path) = icon_path {
                set_by_dotted_path(dict, &icon_path_key, Value::String(icon_path));
            }
        });
    }

    /// `LoadFromDictionary(dict)`: loads the name, if stored, and the icon path.
    /// The icon is not loaded from disk. Returns false if there is no icon path.
    pub fn load_from_dictionary(&mut self, dict: &Dict) -> bool {
        let app_key = format!("{}.{}", Self::K_KEY_APPS, self.app_id);
        let name_key = format!("{app_key}.{K_KEY_NAME}");
        let icon_path_key = format!("{app_key}.{K_KEY_ICON}");

        // If there is no title stored, do not stop, sometimes only icon is cached.
        if let Some(Value::String(name)) = find_by_dotted_path(dict, &name_key) {
            self.name = name.clone();
        }

        let Some(Value::String(icon_path)) = find_by_dotted_path(dict, &icon_path_key) else {
            return false;
        };
        self.icon_path = PathBuf::from(icon_path);
        true
    }

    /// `DecodeIcon(callback)`: starts loading the icon from `icon_path_`. A call
    /// cancels the previous request, whose callback then does not run.
    pub fn decode_icon(&mut self, queue: &TaskQueue, callback: DecodeIconCallback) {
        let mut loader = KioskAppIconLoader::new();
        let slot: Weak<RefCell<Option<KioskAppIconLoader>>> =
            Rc::downgrade(&self.kiosk_app_icon_loader);
        // `OnIconDecoded`: the loader is released before the callback runs.
        loader.start(
            queue,
            self.icon_path.clone(),
            Box::new(move |result| {
                if let Some(slot) = slot.upgrade() {
                    let finished = slot.borrow_mut().take();
                    drop(finished);
                }
                callback(result);
            }),
        );
        let previous = self.kiosk_app_icon_loader.borrow_mut().replace(loader);
        drop(previous);
    }

    /// `SaveIcon(icon, cache_dir)`: encodes `icon` as PNG with `backend`, writes it
    /// to `cache_dir` in the background, and sets `icon_path`. An icon that cannot
    /// be encoded is not saved.
    pub fn save_icon<B: SkiaCodecs>(&mut self, backend: &B, icon: &SkBitmap, cache_dir: &Path) {
        let Some(image_data) = PngCodec::encode_bgra_sk_bitmap(backend, icon, false) else {
            return;
        };
        let icon_path = icon_path_for(cache_dir, &self.app_id);
        post_task({
            let icon_path = icon_path.clone();
            move || save_icon_to_local(icon_path, image_data)
        });
        self.icon_path = icon_path;
    }

    /// `ClearCache()`: removes the app from Local State, and deletes the cached
    /// icon in the background.
    pub fn clear_cache(&self) {
        let app_key = format!("{}.{}", Self::K_KEY_APPS, self.app_id);
        let mut dict_update = ScopedDictPrefUpdate::new(self.local_state, &self.dictionary_name);
        dict_update.get(|dict| remove_dictionary_path(dict, &app_key));

        if !self.icon_path.as_os_str().is_empty() {
            let icon_path = self.icon_path.clone();
            post_task(move || {
                let _ = std::fs::remove_file(icon_path);
            });
        }
    }
}
