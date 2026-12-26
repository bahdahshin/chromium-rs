// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/configurator.h`, an interface.
//!
//! The methods whose types live in other slices (`CrxDownloaderFactory`,
//! `PersistedData`, `ProtocolHandlerFactory`, `CrxCache`) are not here yet. They
//! are listed as missing in `PORTED.tsv`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use components_prefs_s2::pref_service::PrefService;
use url_s2::gurl::GURL;

use crate::network::NetworkFetcherFactory;
use crate::patcher::PatcherFactory;
use crate::unzipper::UnzipperFactory;
use crate::version::Version;

/// `UpdaterStateAttributes`.
pub type UpdaterStateAttributes = BTreeMap<String, String>;

/// `UpdaterStateProvider`: a callback that takes `is_machine`. `None` is a null
/// callback.
pub type UpdaterStateProvider = Option<Rc<dyn Fn(bool) -> UpdaterStateAttributes>>;

/// `Configurator`. Shared with `Rc`, so the methods take `&self`.
pub trait Configurator {
    /// Delay from calling `Start()` to the first update check.
    fn initial_delay(&self) -> TimeDelta;

    /// Delay to every subsequent update check. Zero means don't check.
    fn next_check_delay(&self) -> TimeDelta;

    /// Minimum delta time before an on-demand check is allowed for the same
    /// component.
    fn on_demand_delay(&self) -> TimeDelta;

    /// The time delay between applying updates for different components.
    fn update_delay(&self) -> TimeDelta;

    /// The URLs for the update checks, tried in order. HTTPS URLs come first.
    fn update_url(&self) -> Vec<GURL>;

    /// The URLs for pings. Empty if and only if pings are disabled.
    fn ping_url(&self) -> Vec<GURL>;

    /// The prod id, used as a prefix in some version strings.
    fn get_prod_id(&self) -> String;

    /// The version of the application. Used to compare the component manifests.
    fn get_browser_version(&self) -> Version;

    /// The value for the `updaterchannel=` and `prodchannel=` parameters.
    fn get_channel(&self) -> String;

    /// The language of the present locale, such as "en" or "en-US".
    fn get_lang(&self) -> String;

    /// The long name of the OS, such as "Windows" or "Mac OS X".
    fn get_os_long_name(&self) -> String;

    /// The device's form factor name, such as "desktop" or "phone".
    fn get_device_form_factor(&self) -> String;

    /// Parameters added to each url request.
    fn extra_request_params(&self) -> BTreeMap<String, String>;

    /// A hint for the order of download urls. Empty if no policy is in effect.
    fn get_download_preference(&self) -> String;

    fn get_network_fetcher_factory(&self) -> Rc<dyn NetworkFetcherFactory>;

    fn get_unzipper_factory(&self) -> Rc<dyn UnzipperFactory>;

    fn get_patcher_factory(&self) -> Rc<dyn PatcherFactory>;

    /// True if the background downloader can be used for non on-demand
    /// components.
    fn enabled_background_downloader(&self) -> bool;

    /// True if signing of update checks is enabled.
    fn enabled_cup_signing(&self) -> bool;

    /// True if Chrome is installed for the current user only.
    fn is_per_user_install(&self) -> bool;

    /// True or false if the machine is managed, or `None` if the platform does
    /// not support client management.
    fn is_machine_externally_managed(&self) -> Option<bool>;

    /// The preferences service, or `None` if there is none. The C++ pointer is
    /// owned by the embedder, so the caller keeps its own reference.
    fn get_pref_service(&self) -> Option<Rc<PrefService>>;

    fn get_updater_state_provider(&self) -> UpdaterStateProvider;

    /// The directory that downloaders keep cached files under. The directory may
    /// not exist.
    fn get_download_cache_root(&self) -> Option<PathBuf>;

    /// The names of the required components. The C++ method exists only in
    /// Chrome for Testing builds. Here it is always present.
    fn get_required_components(&self) -> Vec<String>;

    fn is_connection_metered(&self) -> bool;

    /// True if a visible or focused page is loading.
    fn is_visible_page_loading(&self) -> bool;
}
