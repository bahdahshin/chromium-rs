// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/remote_apps/remote_apps_model.{h,cc}`.
//!
//! The apps and the folders of the remote apps, with their ids from an
//! [`IdGenerator`]. The C++ `CHECK`s are `assert!`s with a `# Panics` note.

use std::collections::{BTreeMap, BTreeSet};

use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

use crate::id_generator::{GuidIdGenerator, IdGenerator};

/// `RemoteAppsModel::AppInfo`.
#[derive(Clone, Default)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub icon_url: GURL,
    /// The folder of the app. Empty if the app is not in a folder.
    pub folder_id: String,
    pub icon: ImageSkia,
    pub add_to_front: bool,
}

impl AppInfo {
    pub fn new(
        id: String,
        name: String,
        icon_url: GURL,
        folder_id: String,
        add_to_front: bool,
    ) -> Self {
        Self {
            id,
            name,
            icon_url,
            folder_id,
            icon: ImageSkia::default(),
            add_to_front,
        }
    }
}

/// `RemoteAppsModel::FolderInfo`.
#[derive(Clone, Debug, Default)]
pub struct FolderInfo {
    pub id: String,
    pub name: String,
    pub add_to_front: bool,
    /// The ids of the apps in the folder.
    pub items: BTreeSet<String>,
}

impl FolderInfo {
    pub fn new(id: String, name: String, add_to_front: bool) -> Self {
        Self {
            id,
            name,
            add_to_front,
            items: BTreeSet::new(),
        }
    }
}

/// The model of the remote apps and their folders.
pub struct RemoteAppsModel {
    id_generator: Box<dyn IdGenerator>,
    app_map: BTreeMap<String, AppInfo>,
    folder_map: BTreeMap<String, FolderInfo>,
}

impl Default for RemoteAppsModel {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteAppsModel {
    /// Creates an empty model whose ids are random GUIDs.
    pub fn new() -> Self {
        Self {
            id_generator: Box::new(GuidIdGenerator::new()),
            app_map: BTreeMap::new(),
            folder_map: BTreeMap::new(),
        }
    }

    /// Adds an app. If `folder_id` is not empty, the folder must exist (see
    /// [`RemoteAppsModel::has_folder`]), and the app is added to it.
    ///
    /// # Panics
    ///
    /// Panics if `folder_id` is not empty and there is no such folder.
    pub fn add_app(
        &mut self,
        name: &str,
        icon_url: GURL,
        folder_id: &str,
        add_to_front: bool,
    ) -> &mut AppInfo {
        assert!(
            folder_id.is_empty() || self.folder_map.contains_key(folder_id),
            "the folder of the app does not exist"
        );
        let id = self.id_generator.generate_id();
        if !folder_id.is_empty() {
            if let Some(folder_info) = self.folder_map.get_mut(folder_id) {
                folder_info.items.insert(id.clone());
            }
        }
        // As the C++ insert, an existing app with the same id is kept.
        self.app_map.entry(id.clone()).or_insert_with(|| {
            AppInfo::new(
                id,
                name.to_owned(),
                icon_url,
                folder_id.to_owned(),
                add_to_front,
            )
        })
    }

    /// Whether an app with the id exists.
    pub fn has_app(&self, id: &str) -> bool {
        self.app_map.contains_key(id)
    }

    /// The app with the id.
    ///
    /// # Panics
    ///
    /// Panics if there is no such app.
    pub fn get_app_info(&mut self, id: &str) -> &mut AppInfo {
        let Some(app) = self.app_map.get_mut(id) else {
            panic!("the app {id} does not exist");
        };
        app
    }

    /// All the apps, by id.
    pub fn get_all_app_info(&self) -> &BTreeMap<String, AppInfo> {
        &self.app_map
    }

    /// Adds a folder.
    pub fn add_folder(&mut self, folder_name: &str, add_to_front: bool) -> &mut FolderInfo {
        let folder_id = self.id_generator.generate_id();
        // As the C++ insert, an existing folder with the same id is kept.
        self.folder_map
            .entry(folder_id.clone())
            .or_insert_with(|| FolderInfo::new(folder_id, folder_name.to_owned(), add_to_front))
    }

    /// Whether a folder with the id exists.
    pub fn has_folder(&self, folder_id: &str) -> bool {
        self.folder_map.contains_key(folder_id)
    }

    /// The folder with the id.
    ///
    /// # Panics
    ///
    /// Panics if there is no such folder.
    pub fn get_folder_info(&mut self, folder_id: &str) -> &mut FolderInfo {
        let Some(folder) = self.folder_map.get_mut(folder_id) else {
            panic!("the folder {folder_id} does not exist");
        };
        folder
    }

    /// Deletes the app. It is also removed from its folder.
    ///
    /// # Panics
    ///
    /// Panics if there is no such app.
    pub fn delete_app(&mut self, id: &str) {
        assert!(self.has_app(id), "the app {id} does not exist");
        let Some(app) = self.app_map.remove(id) else {
            return;
        };
        if !app.folder_id.is_empty() {
            if let Some(folder) = self.folder_map.get_mut(&app.folder_id) {
                folder.items.remove(id);
            }
        }
    }

    /// Deletes the folder. Its apps are moved out of it.
    ///
    /// # Panics
    ///
    /// Panics if there is no such folder, or if an item of the folder is not an
    /// app of the model.
    pub fn delete_folder(&mut self, folder_id: &str) {
        assert!(
            self.has_folder(folder_id),
            "the folder {folder_id} does not exist"
        );
        let Some(folder) = self.folder_map.remove(folder_id) else {
            return;
        };
        for id in &folder.items {
            let Some(info) = self.app_map.get_mut(id) else {
                panic!("the app {id} of the folder does not exist");
            };
            info.folder_id.clear();
        }
    }

    /// Replaces the id generator, for tests.
    pub fn set_id_generator_for_testing(&mut self, id_generator: Box<dyn IdGenerator>) {
        self.id_generator = id_generator;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id_generator::FakeIdGenerator;
    use url_parse_s1::gurl;

    const ID1: &str = "id1";
    const ID2: &str = "id2";
    const ID3: &str = "id3";

    /// `SetUpModel`: a model whose ids are id1, id2 and id3.
    fn set_up_model() -> RemoteAppsModel {
        let mut model = RemoteAppsModel::new();
        let ids = [ID1, ID2, ID3].map(str::to_owned);
        model.set_id_generator_for_testing(Box::new(FakeIdGenerator::new(&ids)));
        model
    }

    /// `RemoteAppsModelUnittest.AddApp`.
    #[test]
    fn add_app() {
        let name = "name";
        let icon_url = gurl("https://icon.example/");
        let mut model = set_up_model();
        let info = model.add_app(name, icon_url.clone(), "", true);
        assert_eq!(ID1, info.id);
        assert_eq!(name, info.name);
        assert_eq!(icon_url, info.icon_url);
        assert_eq!("", info.folder_id);
        assert!(info.add_to_front);
        let id = info.id.clone();
        assert!(model.has_app(&id));

        // GetAppInfo.
        let info2 = model.get_app_info(&id);
        assert_eq!(ID1, info2.id);
        assert_eq!(name, info2.name);
        assert_eq!(icon_url, info2.icon_url);
        assert_eq!("", info2.folder_id);
        assert!(info2.add_to_front);

        model.delete_app(&id);
        assert!(!model.has_app(&id));
    }

    /// `RemoteAppsModelUnittest.GetAllAppInfo`.
    #[test]
    fn get_all_app_info() {
        let icon_url = gurl("https://icon.example/1");
        let icon_url2 = gurl("https://icon.example/2");
        let mut model = set_up_model();
        model.add_app("name", icon_url.clone(), "", false);
        model.add_app("name2", icon_url2.clone(), "", true);

        let infos = model.get_all_app_info();
        assert_eq!(2, infos.len());
        let info = &infos[ID1];
        assert_eq!(ID1, info.id);
        assert_eq!("name", info.name);
        assert_eq!(icon_url, info.icon_url);
        assert!(!info.add_to_front);
        let info2 = &infos[ID2];
        assert_eq!(ID2, info2.id);
        assert_eq!("name2", info2.name);
        assert_eq!(icon_url2, info2.icon_url);
        assert!(info2.add_to_front);
    }

    /// `RemoteAppsModelUnittest.AddFolder`.
    #[test]
    fn add_folder() {
        let folder_name = "folder_name";
        let mut model = set_up_model();
        let folder_info = model.add_folder(folder_name, true);
        let folder_id = folder_info.id.clone();
        assert_eq!(ID1, folder_id);
        assert_eq!(folder_name, folder_info.name);
        assert_eq!(0, folder_info.items.len());
        assert!(folder_info.add_to_front);

        // GetFolderInfo.
        let folder_info2 = model.get_folder_info(&folder_id);
        assert_eq!(ID1, folder_id);
        assert_eq!(folder_name, folder_info2.name);
        assert_eq!(0, folder_info2.items.len());
        assert!(folder_info2.add_to_front);

        model.delete_folder(&folder_id);
        assert!(!model.has_folder(&folder_id));
    }

    /// `RemoteAppsModelUnittest.FolderWithMultipleApps`.
    #[test]
    fn folder_with_multiple_apps() {
        let folder_name = "folder_name";
        let name = "name";
        let icon_url = gurl("https://icon.example/");
        let mut model = set_up_model();
        let folder_id = model.add_folder(folder_name, false).id.clone();
        assert_eq!(ID1, folder_id);
        assert_eq!(0, model.get_folder_info(&folder_id).items.len());
        assert!(model.has_folder(&folder_id));

        let info_id = model
            .add_app(name, icon_url.clone(), &folder_id, false)
            .id
            .clone();
        assert_eq!(ID2, info_id);
        assert_eq!(folder_id, model.get_app_info(&info_id).folder_id);
        assert_eq!(1, model.get_folder_info(&folder_id).items.len());
        assert!(model.get_folder_info(&folder_id).items.contains(&info_id));

        // Add a second app.
        let info2_id = model.add_app(name, icon_url, &folder_id, false).id.clone();
        assert_eq!(ID3, info2_id);
        assert_eq!(2, model.get_folder_info(&folder_id).items.len());
        assert!(model.get_folder_info(&folder_id).items.contains(&info2_id));

        // The app is removed from the folder when the app is deleted.
        model.delete_app(&info_id);
        assert_eq!(1, model.get_folder_info(&folder_id).items.len());

        // The apps are removed from the folder when the folder is deleted.
        model.delete_folder(&folder_id);
        assert_eq!("", model.get_app_info(&info2_id).folder_id);
    }

    #[test]
    #[should_panic]
    fn add_app_to_missing_folder_panics() {
        let mut model = set_up_model();
        model.add_app("App", gurl("https://icon.example/"), "missing", false);
    }

    #[test]
    fn delete_app_removes_it_from_folder() {
        let mut model = set_up_model();
        let folder_id = model.add_folder("Folder", false).id.clone();
        let app_id = model
            .add_app("App", gurl("https://icon.example/"), &folder_id, false)
            .id
            .clone();
        model.delete_app(&app_id);
        assert!(!model.has_app(&app_id));
        assert!(model.get_folder_info(&folder_id).items.is_empty());
    }

    #[test]
    fn duplicate_id_keeps_the_first_app() {
        let mut model = RemoteAppsModel::new();
        let ids = ["same", "same"].map(str::to_owned);
        model.set_id_generator_for_testing(Box::new(FakeIdGenerator::new(&ids)));
        model.add_app("First", GURL::default(), "", false);
        model.add_app("Second", GURL::default(), "", false);
        assert_eq!("First", model.get_app_info("same").name);
        assert_eq!(1, model.get_all_app_info().len());
    }

    #[test]
    #[should_panic]
    fn get_missing_app_panics() {
        let mut model = RemoteAppsModel::new();
        model.get_app_info("missing");
    }
}
