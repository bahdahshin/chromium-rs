// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/app_stream_launcher_data_model.{h,cc}`:
//! the data of the App Stream mini launcher, which lists the apps of the phone
//! that can be streamed to Chrome OS.
//!
//! ## Differences from the C++
//! - The app names are sorted by their Unicode lowercase form with the standard
//!   library, not with `base::i18n::ToLower` (ICU). The order is the same for
//!   ordinary names. Names are compared as UTF-8, so a name with a character
//!   above U+FFFF can sort differently than in UTF-16.
//! - `std::sort` is not stable, while the sort here is. Apps whose lowercase names
//!   are equal can therefore be in a different order than in the C++.
//! - The `PA_LOG(INFO)` in `SetAppList` is not written: logging is not ported.
//! - Observers are held weakly, as `ObserverList` holds them. A dropped observer
//!   is skipped.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::App;

use crate::notification::AppMetadata;

/// `AppStreamLauncherDataModel::Observer`. Both methods do nothing by default.
pub trait Observer {
    /// `OnShouldShowMiniLauncherChanged()`.
    fn on_should_show_mini_launcher_changed(&self) {}

    /// `OnAppListChanged()`.
    fn on_app_list_changed(&self) {}
}

/// `ash::phonehub::AppStreamLauncherDataModel`.
#[derive(Default)]
pub struct AppStreamLauncherDataModel {
    /// Whether the App Stream Mini Launcher should be shown when the status is
    /// "phone connected" or not.
    should_show_app_stream_launcher: bool,
    launcher_height: i32,
    launcher_width: i32,
    apps_list: Vec<AppMetadata>,
    apps_list_sorted_by_name: Vec<AppMetadata>,
    observer_list: ObserverList<dyn Observer>,
}

/// `SortStreamableAppsList`: sorts by the lowercase visible name.
fn sort_streamable_apps_list(streamable_apps: &mut [AppMetadata]) {
    streamable_apps.sort_by(|a, b| {
        a.visible_app_name
            .to_lowercase()
            .cmp(&b.visible_app_name.to_lowercase())
    });
}

impl AppStreamLauncherDataModel {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver(observer)`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    /// `SetShouldShowMiniLauncher(should_show_mini_launcher)`: sets the flag and
    /// tells the observers.
    pub fn set_should_show_mini_launcher(&mut self, should_show_mini_launcher: bool) {
        self.should_show_app_stream_launcher = should_show_mini_launcher;
        self.observer_list
            .notify(|observer| observer.on_should_show_mini_launcher_changed());
    }

    /// `GetShouldShowMiniLauncher()`.
    pub fn get_should_show_mini_launcher(&self) -> bool {
        self.should_show_app_stream_launcher
    }

    /// `launcher_height()`.
    pub fn launcher_height(&self) -> i32 {
        self.launcher_height
    }

    /// `launcher_width()`.
    pub fn launcher_width(&self) -> i32 {
        self.launcher_width
    }

    /// `SetLauncherSize(height, width)`.
    pub fn set_launcher_size(&mut self, height: i32, width: i32) {
        self.launcher_height = height;
        self.launcher_width = width;
    }

    /// `ResetState()`: resets the flag without telling the observers.
    pub fn reset_state(&mut self) {
        self.should_show_app_stream_launcher = false;
    }

    /// `SetAppList(streamable_apps)`: replaces both lists, and tells the observers.
    pub fn set_app_list(&mut self, streamable_apps: &[AppMetadata]) {
        self.apps_list = streamable_apps.to_vec();
        self.apps_list_sorted_by_name = streamable_apps.to_vec();
        // Alphabetically sort the app list.
        sort_streamable_apps_list(&mut self.apps_list_sorted_by_name);
        self.observer_list
            .notify(|observer| observer.on_app_list_changed());
    }

    /// `GetAppsList()`: the apps in the order they were added.
    pub fn get_apps_list(&self) -> &[AppMetadata] {
        &self.apps_list
    }

    /// `GetAppsListSortedByName()`: the apps sorted by their lowercase name.
    pub fn get_apps_list_sorted_by_name(&self) -> &[AppMetadata] {
        &self.apps_list_sorted_by_name
    }

    /// `AddAppToList(app)`: appends the app to both lists, and tells the observers.
    pub fn add_app_to_list(&mut self, app: &AppMetadata) {
        self.apps_list.push(app.clone());
        // Alphabetically sort the app list.
        self.apps_list_sorted_by_name.push(app.clone());
        sort_streamable_apps_list(&mut self.apps_list_sorted_by_name);
        self.observer_list
            .notify(|observer| observer.on_app_list_changed());
    }

    /// `RemoveAppFromList(app_to_remove)`: removes every app with the package name
    /// of `app_to_remove` from both lists, and tells the observers.
    pub fn remove_app_from_list(&mut self, app_to_remove: App) {
        let package_name = app_to_remove.package_name;
        self.apps_list
            .retain(|app| app.package_name != package_name);
        self.apps_list_sorted_by_name
            .retain(|app| app.package_name != package_name);
        self.observer_list
            .notify(|observer| observer.on_app_list_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::AppStreamabilityStatus;
    use ui_gfx_s1::image::Image;

    /// `FakeObserver`: records which callbacks ran.
    #[derive(Default)]
    struct FakeObserver {
        is_should_show_mini_launcher_changed: Cell<bool>,
        is_app_list_changed: Cell<bool>,
    }

    impl Observer for FakeObserver {
        fn on_should_show_mini_launcher_changed(&self) {
            self.is_should_show_mini_launcher_changed.set(true);
        }

        fn on_app_list_changed(&self) {
            self.is_app_list_changed.set(true);
        }
    }

    /// The fixture: the model, and a fake observer added to it.
    struct Fixture {
        model: AppStreamLauncherDataModel,
        fake_observer: Rc<FakeObserver>,
        observer: Rc<dyn Observer>,
    }

    impl Fixture {
        fn new() -> Self {
            let fake_observer = Rc::new(FakeObserver::default());
            let observer: Rc<dyn Observer> = fake_observer.clone();
            let model = AppStreamLauncherDataModel::new();
            model.add_observer(&observer);
            Self {
                model,
                fake_observer,
                observer,
            }
        }
    }

    impl Drop for Fixture {
        /// `TearDown()`: removes the observer.
        fn drop(&mut self) {
            self.model.remove_observer(&self.observer);
        }
    }

    fn app(name: &str, package: &str, user_id: i64) -> AppMetadata {
        AppMetadata::new(
            name,
            package,
            Image::default(),
            None,
            None,
            true,
            user_id,
            AppStreamabilityStatus::STREAMABLE,
        )
    }

    #[test]
    fn set_should_show_mini_launcher() {
        let mut f = Fixture::new();
        f.model.set_should_show_mini_launcher(true);
        assert!(f.model.get_should_show_mini_launcher());
        assert!(f.fake_observer.is_should_show_mini_launcher_changed.get());
    }

    #[test]
    fn reset_state() {
        let mut f = Fixture::new();
        f.model.reset_state();
        assert!(!f.model.get_should_show_mini_launcher());
    }

    #[test]
    fn set_apps_list() {
        let mut f = Fixture::new();
        let apps_list = vec![
            app("GPay", "com.fakeapp1", 1),
            app("Gboard", "com.fakeapp2", 1),
        ];

        f.model.set_app_list(&apps_list);

        assert!(f.fake_observer.is_app_list_changed.get());
        assert_eq!(f.model.get_apps_list().len(), 2);
        assert_eq!(f.model.get_apps_list()[0].visible_app_name, "GPay");
        assert_eq!(f.model.get_apps_list()[1].visible_app_name, "Gboard");
        assert_eq!(f.model.get_apps_list_sorted_by_name().len(), 2);
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[0].visible_app_name,
            "Gboard"
        );
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[1].visible_app_name,
            "GPay"
        );
    }

    #[test]
    fn add_app_to_list() {
        let mut f = Fixture::new();
        let apps_list = vec![
            app("GPay", "com.fakeapp1", 1),
            app("Gboard", "com.fakeapp2", 1),
        ];
        f.model.set_app_list(&apps_list);

        f.model
            .add_app_to_list(&app("added_app", "com.fakeapp3", 1));
        f.model
            .add_app_to_list(&app("a_added_app", "com.fakeapp3", 1));

        assert!(f.fake_observer.is_app_list_changed.get());
        assert_eq!(f.model.get_apps_list().len(), 4);
        assert_eq!(f.model.get_apps_list()[0].visible_app_name, "GPay");
        assert_eq!(f.model.get_apps_list()[1].visible_app_name, "Gboard");
        assert_eq!(f.model.get_apps_list()[2].visible_app_name, "added_app");
        assert_eq!(f.model.get_apps_list()[3].visible_app_name, "a_added_app");
        assert_eq!(f.model.get_apps_list_sorted_by_name().len(), 4);
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[0].visible_app_name,
            "a_added_app"
        );
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[1].visible_app_name,
            "added_app"
        );
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[2].visible_app_name,
            "Gboard"
        );
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[3].visible_app_name,
            "GPay"
        );
    }

    #[test]
    fn remove_app_from_list() {
        let mut f = Fixture::new();
        let apps_list = vec![
            app("GPay", "com.fakeapp1", 1),
            app("Gboard", "com.fakeapp2", 1),
        ];
        f.model.set_app_list(&apps_list);

        let app_to_remove = App {
            package_name: "com.fakeapp1".to_string(),
            visible_name: "GPay".to_string(),
            ..Default::default()
        };
        f.model.remove_app_from_list(app_to_remove);

        assert!(f.fake_observer.is_app_list_changed.get());
        assert_eq!(f.model.get_apps_list().len(), 1);
        assert_eq!(f.model.get_apps_list()[0].visible_app_name, "Gboard");
        assert_eq!(f.model.get_apps_list_sorted_by_name().len(), 1);
        assert_eq!(
            f.model.get_apps_list_sorted_by_name()[0].visible_app_name,
            "Gboard"
        );
    }

    #[test]
    fn set_launcher_size() {
        let mut f = Fixture::new();
        f.model.set_launcher_size(400, 300);
        assert_eq!(f.model.launcher_height(), 400);
        assert_eq!(f.model.launcher_width(), 300);
    }
}
