// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `account_tracker_service_unittest.cc` that drive the
//! tracker and the preferences. The tests that also drive the account fetcher
//! are in `fetch.rs` (with a fake of the fetcher) and `fetcher.rs` (with the
//! real service). See lib.rs.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use components_metrics_s2::signin_constants::NO_HOSTED_DOMAIN_FOUND;
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedListPrefUpdate;
use components_signin_s1::account_capabilities_constants::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME as CAN_SHOW_HISTORY_NAME;
use components_signin_s1::signin_pref_names as pref_names;
use components_signin_s1::tribool::Tribool;
use components_signin_s3::signin_switches::GAIA_ACCOUNT_ID_ENFORCEMENT;
use components_signin_s4::avatar_icon_util::{
    get_avatar_image_url_with_options, AvatarCropType, ACCOUNT_INFO_IMAGE_SIZE,
};
use components_signin_s5::account_info::AccountInfoBuilder;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::skia::{Bitmap, ImageInfo};
use ui_gfx_s1::image::Image;
use url_parse_s1::{gurl, Url};

use super::*;
use crate::account_capabilities::AccountCapabilities;
use crate::account_info_util::{ACCOUNT_ID_KEY, LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY};
use crate::test_support::make_pref_service;

/// The action run on an account update, if set.
type UpdatedAction = Rc<RefCell<Option<Rc<dyn Fn(&TrackedAccountInfo)>>>>;

/// A preference service with the preferences of the tracker, and an in-memory
/// user store.
fn make_prefs(is_chromeos: bool) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    register_prefs_on(&registry, is_chromeos);
    // The fixture of the C++ test registers the fetcher's pref too.
    crate::account_fetcher_service::register_prefs_on(&registry);
    make_pref_service(registry)
}

/// A directory that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "account-tracker-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Start from nothing, in case an earlier run left the folder behind.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.clone()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackingEventType {
    Updated,
    Removed,
}

/// One call of an account callback, as the C++ `TrackingEvent` records it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrackingEvent {
    kind: TrackingEventType,
    account_id: CoreAccountId,
    gaia_id: GaiaId,
    email: String,
}

fn updated(account_id: &CoreAccountId, gaia_id: &GaiaId, email: &str) -> TrackingEvent {
    TrackingEvent {
        kind: TrackingEventType::Updated,
        account_id: account_id.clone(),
        gaia_id: gaia_id.clone(),
        email: email.to_owned(),
    }
}

fn removed(account_id: &CoreAccountId, gaia_id: &GaiaId, email: &str) -> TrackingEvent {
    TrackingEvent {
        kind: TrackingEventType::Removed,
        ..updated(account_id, gaia_id, email)
    }
}

fn key_email(key: &str) -> String {
    format!("{key}@gmail.com")
}

fn key_gaia_id(key: &str) -> GaiaId {
    GaiaId::new(format!("gaia-{key}"))
}

fn key_account_id(key: &str) -> CoreAccountId {
    CoreAccountId::from_gaia_id(&key_gaia_id(key))
}

fn key_full_name(key: &str) -> String {
    format!("full-name-{key}")
}

fn key_given_name(key: &str) -> String {
    format!("given-name-{key}")
}

fn key_locale(key: &str) -> String {
    format!("locale-{key}")
}

fn key_picture_url(key: &str) -> String {
    format!("https://example.com/-{key}/AAAAAAAAAAI/AAAAAAAAACQ/Efg/photo.jpg")
}

/// The picture URL of the account at the size that the tracker stores.
fn key_picture_url_with_size(key: &str) -> String {
    let url = get_avatar_image_url_with_options(
        &Url::default(),
        &gurl(&key_picture_url(key)),
        ACCOUNT_INFO_IMAGE_SIZE,
        true,
        AvatarCropType::Default,
    );
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `gfx::test::CreateImage(size)`: a square bitmap, zero-filled.
fn create_image(size: i32) -> Image {
    let bitmap = Bitmap::new(ImageInfo::n32_premul(size, size)).expect("bitmap");
    Image::create_from_1x_bitmap(bitmap).expect("image")
}

/// Builds a dictionary of string values, for the account lists in the prefs.
fn account_dict(pairs: &[(&str, &str)]) -> Value {
    let mut dict = Dict::new();
    for (key, value) in pairs {
        dict.insert((*key).to_owned(), Value::String((*value).to_owned()));
    }
    Value::Dict(dict)
}

/// Appends `value` to the list of accounts in the prefs.
fn append_to_prefs(prefs: &PrefService, value: Value) {
    ScopedListPrefUpdate::new(prefs, pref_names::ACCOUNT_INFO).get(|list| list.push(value));
}

/// The string at `key` of the account dictionary at `index` of the prefs.
fn pref_string(prefs: &PrefService, index: usize, key: &str) -> Option<String> {
    let list = prefs.get_list(pref_names::ACCOUNT_INFO);
    list.get(index)?
        .as_dict()?
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

fn has_account_in_prefs(prefs: &PrefService, account_id: &CoreAccountId) -> bool {
    prefs
        .get_list(pref_names::ACCOUNT_INFO)
        .iter()
        .any(|value| {
            value
                .as_dict()
                .and_then(|dict| dict.get(ACCOUNT_ID_KEY))
                .and_then(Value::as_str)
                == Some(account_id.as_str())
        })
}

/// The fixture of the C++ `AccountTrackerServiceTest`, without the fetcher.
struct Fixture {
    prefs: Rc<PrefService>,
    task_queue: TaskQueue,
    histograms: Histograms,
    features: FeatureList,
    is_chromeos: bool,
    tracker: Option<Rc<AccountTrackerService>>,
    events: Rc<RefCell<Vec<TrackingEvent>>>,
    last_updated: Rc<RefCell<Option<TrackedAccountInfo>>>,
    /// Runs inside the updated callback, after the event is recorded. Tests use
    /// it to remove the account from inside the callback.
    updated_action: UpdatedAction,
    /// The accounts that have a refresh token in the fake token service. Set by
    /// the fake fetcher of the `fetch` tests.
    tokens: Rc<RefCell<BTreeSet<CoreAccountId>>>,
}

impl Fixture {
    fn new(is_chromeos: bool) -> Self {
        Self {
            prefs: make_prefs(is_chromeos),
            task_queue: TaskQueue::default(),
            histograms: Histograms::default(),
            features: FeatureList::default(),
            is_chromeos,
            tracker: None,
            events: Rc::new(RefCell::new(Vec::new())),
            last_updated: Rc::new(RefCell::new(None)),
            updated_action: Rc::new(RefCell::new(None)),
            tokens: Rc::new(RefCell::new(BTreeSet::new())),
        }
    }

    fn enable_gaia_account_id_enforcement(&mut self) {
        self.features
            .set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, true);
    }

    /// `ResetAccountTracker` and friends: drops the tracker, lets its replies
    /// run, and creates a new one over the same preferences.
    fn create_tracker(&mut self, user_data_dir: PathBuf) -> Rc<AccountTrackerService> {
        self.tracker = None;
        self.task_queue.run_until_idle();
        if self.is_chromeos {
            // The C++ fixture sets this before each tracker, too.
            self.prefs.set_integer(
                pref_names::ACCOUNT_ID_MIGRATION_STATE,
                AccountIdMigrationState::NotStarted as i32,
            );
        }
        let tracker = AccountTrackerService::new(
            self.prefs.clone(),
            user_data_dir,
            TrackerEnvironment {
                task_queue: self.task_queue.clone(),
                histograms: self.histograms.clone(),
                features: self.features.clone(),
                is_chromeos: self.is_chromeos,
            },
        );
        let events = self.events.clone();
        let last_updated = self.last_updated.clone();
        let action = self.updated_action.clone();
        tracker.set_on_account_updated_callback(Rc::new(move |info| {
            events.borrow_mut().push(updated(
                info.get_account_id(),
                info.get_gaia_id(),
                info.get_email(),
            ));
            *last_updated.borrow_mut() = Some(info.clone());
            // Clone the action out, so that no borrow is held while it runs.
            let action = action.borrow().clone();
            if let Some(action) = action {
                action(info);
            }
        }));
        let events = self.events.clone();
        tracker.set_on_account_removed_callback(Rc::new(move |info| {
            events.borrow_mut().push(removed(
                info.get_account_id(),
                info.get_gaia_id(),
                info.get_email(),
            ));
        }));
        self.tracker = Some(tracker.clone());
        tracker
    }

    /// The tracker of the fixture.
    fn tracker(&self) -> Rc<AccountTrackerService> {
        self.tracker.clone().expect("a tracker")
    }

    /// `ResetAccountTracker`: drops the tracker and creates a new one with no
    /// user data directory.
    fn reset_tracker(&mut self) -> Rc<AccountTrackerService> {
        self.create_tracker(PathBuf::new())
    }

    /// Drops the tracker and lets its replies run, as `DeleteAccountTracker`.
    fn delete_tracker(&mut self) {
        self.tracker = None;
        self.task_queue.run_until_idle();
    }

    /// `task_environment_.RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.task_queue.run_until_idle();
    }

    /// Returns the events recorded since the last call, and clears them.
    fn take_events(&self) -> Vec<TrackingEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    /// `HistogramTester`: starts counting from now, with a new recorder.
    fn start_histogram_tester(&mut self) {
        self.histograms = Histograms::default();
    }
}

/// `TestRemoveAccountDuringUpdate`: runs `update`, where the callback removes
/// the account. The events and the prefs must show that the account was
/// persisted before the notification, and that it stays removed.
fn test_remove_account_during_update(f: &mut Fixture, key: &str, update: impl FnOnce(&Fixture)) {
    let account_id = key_account_id(key);
    let gaia_id = key_gaia_id(key);
    let email = key_email(key);
    f.take_events();
    let weak: Weak<AccountTrackerService> = Rc::downgrade(&f.tracker());
    let expected_id = account_id.clone();
    let prefs = f.prefs.clone();
    let tokens = f.tokens.clone();
    let action: Rc<dyn Fn(&TrackedAccountInfo)> = Rc::new(move |info| {
        assert_eq!(info.get_account_id(), &expected_id);
        // Updated account state must be persisted to prefs before observers are
        // notified.
        assert!(has_account_in_prefs(&prefs, &expected_id));
        let tracker = weak.upgrade().expect("tracker");
        // As `VerifyAndRemoveAccount`: an account with a token is removed by
        // revoking the token, which stops the tracking.
        let has_token = tokens.borrow().contains(info.get_account_id());
        if has_token {
            tokens.borrow_mut().remove(info.get_account_id());
            tracker.stop_tracking_account(info.get_account_id());
        } else {
            tracker.remove_account(info.get_account_id());
        }
        // `info` must remain valid after removing the entry.
        assert_eq!(info.get_account_id(), &expected_id);
        assert!(!info.get_gaia_id().empty());
    });
    *f.updated_action.borrow_mut() = Some(action);
    update(f);
    *f.updated_action.borrow_mut() = None;

    assert!(f.tracker().get_accounts().is_empty());
    assert!(f.prefs.get_list(pref_names::ACCOUNT_INFO).is_empty());
    assert_eq!(
        f.take_events(),
        vec![
            updated(&account_id, &gaia_id, &email),
            removed(&account_id, &gaia_id, &email),
        ]
    );
}

mod fetch;
mod fetcher;

#[test]
fn basic() {
    let mut f = Fixture::new(false);
    f.reset_tracker();
    assert!(f.tracker().get_accounts().is_empty());
}

#[test]
fn get_account_info_empty() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let info = tracker.get_account_info(&key_account_id("alpha"));
    assert_eq!(info.get_account_id(), &CoreAccountId::default());
}

#[test]
fn persistence_delete_empty() {
    let dir = TempDir::new("delete-empty");
    let mut f = Fixture::new(false);
    f.create_tracker(dir.path());

    // Save to prefs a valid account and an empty one.
    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let a = AccountInfoBuilder::new(&gaia_id, &email)
        .set_account_id(&key_account_id("alpha"))
        .build(&f.features);
    f.tracker().save_to_prefs(&a);
    let empty_account = TrackedAccountInfo::default();
    f.tracker().save_to_prefs(&empty_account);

    // A new tracker loads the accounts, and removes the one with no account ID.
    f.take_events();
    let tracker = f.create_tracker(dir.path());
    let infos = tracker.get_accounts();
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].get_account_id(), a.get_account_id());

    f.delete_tracker();
}

#[test]
fn seed_account_info() {
    let mut f = Fixture::new(false);
    f.reset_tracker();
    let tracker = f.tracker();
    assert!(tracker.get_accounts().is_empty());

    let gaia_id = key_gaia_id("foobar");
    let email = key_email("foobar");
    let email_dotted = key_email("foo.bar");
    let account_id = tracker.pick_account_id_for_account(&gaia_id, &email);
    tracker.seed_account_info_from_gaia_id_and_email(&gaia_id, &email, None);

    let infos = tracker.get_accounts();
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].get_account_id(), &account_id);
    assert_eq!(infos[0].get_gaia_id(), &gaia_id);
    assert_eq!(infos[0].get_email(), email);
    assert!(infos[0].get_last_authentication_access_point().is_none());
    assert_eq!(
        f.take_events(),
        vec![updated(&account_id, &gaia_id, &email)]
    );

    tracker.seed_account_info_from_gaia_id_and_email(&gaia_id, &email_dotted, None);
    let infos = tracker.get_accounts();
    assert_eq!(
        infos.len(),
        1,
        "seeding an existing account adds no account"
    );
    assert_eq!(infos[0].get_account_id(), &account_id);
    assert_eq!(infos[0].get_gaia_id(), &gaia_id);
    assert_eq!(infos[0].get_email(), email_dotted);
    assert_eq!(
        f.take_events(),
        vec![updated(&account_id, &gaia_id, &email_dotted)]
    );
}

#[test]
fn seed_account_info_empty_email() {
    // Not on ChromeOS in C++, where the email is needed for the account ID.
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let gaia_id = key_gaia_id("foobar");
    let account_id = tracker.seed_account_info_from_gaia_id_and_email(&gaia_id, "", None);
    assert!(!account_id.empty());
    let infos = tracker.get_accounts();
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].get_account_id(), &account_id);
    assert_eq!(infos[0].get_gaia_id(), &gaia_id);
    assert!(infos[0].get_email().is_empty());
}

#[test]
fn seed_account_info_full() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let info = AccountInfoBuilder::new(&gaia_id, &email)
        .set_full_name(&key_full_name("alpha"))
        .build(&f.features);
    let account_id = tracker.seed_account_info(info.clone());
    let info = AccountInfoBuilder::from_account_info(&info)
        .set_account_id(&account_id)
        .build(&f.features);

    // Seeding an unknown account works and sends a notification.
    let stored = tracker.get_account_info(info.get_account_id());
    assert_eq!(stored.get_gaia_id(), info.get_gaia_id());
    assert_eq!(stored.get_email(), info.get_email());
    assert_eq!(stored.get_full_name(), info.get_full_name());
    assert_eq!(
        f.take_events(),
        vec![updated(
            info.get_account_id(),
            info.get_gaia_id(),
            info.get_email()
        )]
    );

    // Seeding new full information to an existing account works and sends a
    // notification.
    let info = AccountInfoBuilder::from_account_info(&info)
        .set_given_name(&key_given_name("alpha"))
        .set_hosted_domain(NO_HOSTED_DOMAIN_FOUND)
        .set_locale(&key_locale("alpha"))
        .set_avatar_url(&key_picture_url("alpha"))
        .build(&f.features);
    tracker.seed_account_info(info.clone());
    let stored = tracker.get_account_info(info.get_account_id());
    assert_eq!(stored.get_gaia_id(), info.get_gaia_id());
    assert_eq!(stored.get_email(), info.get_email());
    assert_eq!(stored.get_given_name(), info.get_given_name());
    assert_eq!(
        f.take_events(),
        vec![updated(
            info.get_account_id(),
            info.get_gaia_id(),
            info.get_email()
        )]
    );

    // Seeding invalid information to an existing account does not work and
    // sends no notification.
    let invalid_info =
        AccountInfoBuilder::new(info.get_gaia_id(), info.get_email()).build(&f.features);
    tracker.seed_account_info(invalid_info.clone());
    let stored = tracker.get_account_info(info.get_account_id());
    assert_eq!(stored.get_gaia_id(), info.get_gaia_id());
    assert_ne!(invalid_info.get_given_name(), stored.get_given_name());
    assert!(f.take_events().is_empty());
}

#[test]
fn seed_account_info_with_avatar_image() {
    let dir = TempDir::new("seed-avatar");
    let mut f = Fixture::new(false);
    let tracker = f.create_tracker(dir.path());
    let image_url = key_picture_url_with_size("alpha");

    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let alpha_info = AccountInfoBuilder::new(&gaia_id, &email)
        .set_full_name(&key_full_name("alpha"))
        .set_avatar_url(&key_picture_url("alpha"))
        .set_last_downloaded_avatar_url_with_size(&image_url)
        .set_avatar_image(&create_image(24))
        .build(&f.features);
    let alpha_id = tracker.seed_account_info(alpha_info.clone());

    // Seeding a new account with an avatar image fires only one notification,
    // which already includes the image and the URL.
    assert_eq!(f.take_events(), vec![updated(&alpha_id, &gaia_id, &email)]);
    let last = f.last_updated.borrow().clone().expect("an update");
    assert_eq!(last.get_full_name(), alpha_info.get_full_name());
    let image = last.get_avatar_image().expect("an avatar image");
    assert_eq!(image.width(), 24);
    assert_eq!(
        last.get_last_downloaded_avatar_url_with_size(),
        Some(image_url.as_str())
    );

    // The URL is not persisted until the image is written.
    assert_eq!(f.prefs.get_list(pref_names::ACCOUNT_INFO).len(), 1);
    assert_eq!(
        pref_string(&f.prefs, 0, LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY).as_deref(),
        Some("")
    );

    // Once the image is on disk, the URL is in the prefs.
    f.run_until_idle();
    assert_eq!(
        pref_string(&f.prefs, 0, LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY),
        Some(image_url.clone())
    );
    assert!(tracker.get_image_path_for(alpha_id.as_str()).exists());

    // A second account with an avatar image but no URL (as Android does).
    let beta_gaia_id = key_gaia_id("beta");
    let beta_email = key_email("beta");
    let beta_info = AccountInfoBuilder::new(&beta_gaia_id, &beta_email)
        .set_full_name(&key_full_name("beta"))
        .set_avatar_image(&create_image(24))
        .build(&f.features);
    let beta_id = tracker.seed_account_info(beta_info);
    assert_eq!(
        f.take_events(),
        vec![updated(&beta_id, &beta_gaia_id, &beta_email)]
    );
    let last = f.last_updated.borrow().clone().expect("an update");
    assert_eq!(last.get_avatar_image().expect("an image").width(), 24);
    assert!(last.get_last_downloaded_avatar_url_with_size().is_none());

    f.run_until_idle();
    assert_eq!(f.prefs.get_list(pref_names::ACCOUNT_INFO).len(), 2);
    assert_eq!(
        pref_string(&f.prefs, 1, LAST_DOWNLOADED_IMAGE_URL_WITH_SIZE_KEY).as_deref(),
        Some("")
    );
    assert!(tracker.get_image_path_for(beta_id.as_str()).exists());

    f.delete_tracker();
}

#[test]
fn seed_account_info_does_not_overwrite_existing_avatar() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let image_url = key_picture_url_with_size("alpha");
    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let account_id = tracker.seed_account_info(
        AccountInfoBuilder::new(&gaia_id, &email)
            .set_full_name(&key_full_name("alpha"))
            .set_last_downloaded_avatar_url_with_size(&image_url)
            .set_avatar_image(&create_image(24))
            .build(&f.features),
    );
    f.take_events();

    // Re-seeding with a different avatar image and no other change does not
    // overwrite the avatar, and does not notify.
    tracker.seed_account_info(
        AccountInfoBuilder::new(&gaia_id, &email)
            .set_last_downloaded_avatar_url_with_size("https://example.com/other.png")
            .set_avatar_image(&create_image(32))
            .build(&f.features),
    );
    assert!(f.take_events().is_empty());
    let stored = tracker.get_account_info(&account_id);
    assert_eq!(stored.get_avatar_image().expect("an image").width(), 24);
    assert_eq!(
        stored.get_last_downloaded_avatar_url_with_size(),
        Some(image_url.as_str())
    );

    // A change of another field notifies once, and keeps the avatar and its URL.
    tracker.seed_account_info(
        AccountInfoBuilder::new(&gaia_id, &email)
            .set_given_name(&key_given_name("alpha"))
            .set_last_downloaded_avatar_url_with_size("https://example.com/other.png")
            .set_avatar_image(&create_image(32))
            .build(&f.features),
    );
    assert_eq!(
        f.take_events(),
        vec![updated(&account_id, &gaia_id, &email)]
    );
    let last = f.last_updated.borrow().clone().expect("an update");
    assert_eq!(
        last.get_given_name(),
        Some(key_given_name("alpha").as_str())
    );
    assert_eq!(last.get_avatar_image().expect("an image").width(), 24);
    assert_eq!(
        last.get_last_downloaded_avatar_url_with_size(),
        Some(image_url.as_str())
    );
}

#[test]
fn load_from_prefs_removes_accounts_without_gaia_id() {
    let mut f = Fixture::new(false);
    f.enable_gaia_account_id_enforcement();
    let gaia_alpha = key_gaia_id("alpha");
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", gaia_alpha.as_str()),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );
    // This account has no Gaia ID. It is removed when loaded.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("beta")),
            ("email", &key_email("beta")),
            ("gaia", ""),
        ]),
    );

    let tracker = f.reset_tracker();
    let accounts = tracker.get_accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].get_gaia_id(), &gaia_alpha);
}

#[test]
fn load_from_prefs_migrates_accounts_on_enforcement() {
    let mut f = Fixture::new(true);
    f.enable_gaia_account_id_enforcement();
    let gaia_alpha = key_gaia_id("alpha");
    // This account is keyed by email in prefs.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );

    let tracker = f.reset_tracker();
    assert_eq!(
        tracker.get_migration_state(),
        AccountIdMigrationState::InProgress
    );
    let accounts = tracker.get_accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].get_gaia_id(), &gaia_alpha);
    assert_eq!(
        accounts[0].get_account_id(),
        &CoreAccountId::from_gaia_id(&gaia_alpha)
    );

    // The prefs are keyed by Gaia ID now.
    let list = f.prefs.get_list(pref_names::ACCOUNT_INFO);
    assert_eq!(list.len(), 1);
    assert_eq!(
        pref_string(&f.prefs, 0, ACCOUNT_ID_KEY),
        Some(gaia_alpha.as_str().to_owned())
    );
}

#[test]
fn load_from_prefs_partial_migration() {
    let mut f = Fixture::new(true);
    f.enable_gaia_account_id_enforcement();
    let gaia_alpha = key_gaia_id("alpha");
    // Unmigrated account with stale info.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
            ("given_name", "StaleName"),
        ]),
    );
    // Migrated account with fresh info.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", gaia_alpha.as_str()),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
            ("given_name", "FreshName"),
        ]),
    );

    let tracker = f.reset_tracker();
    assert_eq!(
        tracker.get_migration_state(),
        AccountIdMigrationState::InProgress
    );
    let accounts = tracker.get_accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].get_gaia_id(), &gaia_alpha);
    assert_eq!(
        accounts[0].get_account_id(),
        &CoreAccountId::from_gaia_id(&gaia_alpha)
    );
    assert_eq!(accounts[0].get_given_name(), Some("FreshName"));
}

#[test]
fn migrate_account_id_to_gaia_id() {
    // Enforcement is off, so the ChromeOS migration runs.
    let mut f = Fixture::new(true);
    f.features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
    let gaia_alpha = key_gaia_id("alpha");
    let gaia_beta = key_gaia_id("beta");
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("beta")),
            ("email", &key_email("beta")),
            ("gaia", gaia_beta.as_str()),
        ]),
    );

    f.start_histogram_tester();
    let tracker = f.reset_tracker();
    assert_eq!(
        f.histograms
            .count("Signin.AccountTracker.GaiaIdMigrationState", 1),
        1
    );
    assert_eq!(
        tracker.get_migration_state(),
        AccountIdMigrationState::InProgress
    );

    let alpha_id = CoreAccountId::from_gaia_id(&gaia_alpha);
    let info = tracker.get_account_info(&alpha_id);
    assert_eq!(info.get_account_id(), &alpha_id);
    assert_eq!(info.get_gaia_id(), &gaia_alpha);
    assert_eq!(info.get_email(), key_email("alpha"));

    let beta_id = CoreAccountId::from_gaia_id(&gaia_beta);
    let info = tracker.get_account_info(&beta_id);
    assert_eq!(info.get_account_id(), &beta_id);
    assert_eq!(info.get_gaia_id(), &gaia_beta);
    assert_eq!(info.get_email(), key_email("beta"));

    assert_eq!(tracker.get_accounts().len(), 2);
}

#[test]
fn can_not_migrate_account_id_to_gaia_id() {
    let mut f = Fixture::new(true);
    f.features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
    let gaia_alpha = key_gaia_id("alpha");
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("beta")),
            ("email", &key_email("beta")),
            ("gaia", ""),
        ]),
    );

    f.start_histogram_tester();
    let tracker = f.reset_tracker();
    assert_eq!(
        f.histograms
            .count("Signin.AccountTracker.GaiaIdMigrationState", 0),
        1
    );
    assert_eq!(
        tracker.get_migration_state(),
        AccountIdMigrationState::NotStarted
    );

    let alpha_id = CoreAccountId::from_email(&key_email("alpha"));
    let info = tracker.get_account_info(&alpha_id);
    assert_eq!(info.get_account_id(), &alpha_id);
    assert_eq!(info.get_gaia_id(), &gaia_alpha);
    assert_eq!(info.get_email(), key_email("alpha"));

    let beta_id = CoreAccountId::from_email(&key_email("beta"));
    let info = tracker.get_account_info(&beta_id);
    assert_eq!(info.get_account_id(), &beta_id);
    assert_eq!(info.get_email(), key_email("beta"));

    assert_eq!(tracker.get_accounts().len(), 2);
}

#[test]
fn gaia_id_migration_crash_in_the_middle() {
    let mut f = Fixture::new(true);
    f.features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
    let gaia_alpha = key_gaia_id("alpha");
    let gaia_beta = key_gaia_id("beta");
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("beta")),
            ("email", &key_email("beta")),
            ("gaia", gaia_beta.as_str()),
        ]),
    );
    // The migrated copy of alpha, as left by a partial migration.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", gaia_alpha.as_str()),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );

    f.start_histogram_tester();
    let tracker = f.reset_tracker();
    assert_eq!(
        f.histograms
            .count("Signin.AccountTracker.GaiaIdMigrationState", 1),
        1
    );
    assert_eq!(
        tracker.get_migration_state(),
        AccountIdMigrationState::InProgress
    );

    let alpha_id = CoreAccountId::from_gaia_id(&gaia_alpha);
    let info = tracker.get_account_info(&alpha_id);
    assert_eq!(info.get_account_id(), &alpha_id);
    assert_eq!(info.get_gaia_id(), &gaia_alpha);
    assert_eq!(info.get_email(), key_email("alpha"));

    let beta_id = CoreAccountId::from_gaia_id(&gaia_beta);
    let info = tracker.get_account_info(&beta_id);
    assert_eq!(info.get_account_id(), &beta_id);
    assert_eq!(info.get_gaia_id(), &gaia_beta);
    assert_eq!(info.get_email(), key_email("beta"));
    assert_eq!(tracker.get_accounts().len(), 2);

    // The next start finds the migration done.
    let tracker = f.reset_tracker();
    assert_eq!(
        f.histograms
            .count("Signin.AccountTracker.GaiaIdMigrationState", 2),
        1
    );
    assert_eq!(tracker.get_migration_state(), AccountIdMigrationState::Done);
    let info = tracker.get_account_info(&alpha_id);
    assert_eq!(info.get_account_id(), &alpha_id);
    assert_eq!(info.get_email(), key_email("alpha"));
    let info = tracker.get_account_info(&beta_id);
    assert_eq!(info.get_account_id(), &beta_id);
    assert_eq!(info.get_email(), key_email("beta"));
    assert_eq!(tracker.get_accounts().len(), 2);
}

#[test]
fn count_of_loaded_accounts_no_account() {
    let mut f = Fixture::new(false);
    f.start_histogram_tester();
    f.reset_tracker();
    assert_eq!(
        f.histograms
            .samples("Signin.AccountTracker.CountOfLoadedAccounts"),
        vec![0]
    );
}

#[test]
fn count_of_loaded_accounts_two_accounts() {
    let mut f = Fixture::new(false);
    let gaia_alpha = key_gaia_id("alpha");
    let gaia_beta = key_gaia_id("beta");
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", gaia_alpha.as_str()),
            ("email", &key_email("alpha")),
            ("gaia", gaia_alpha.as_str()),
        ]),
    );
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", gaia_beta.as_str()),
            ("email", &key_email("beta")),
            ("gaia", gaia_beta.as_str()),
        ]),
    );
    f.start_histogram_tester();
    f.reset_tracker();
    assert_eq!(
        f.histograms
            .samples("Signin.AccountTracker.CountOfLoadedAccounts"),
        vec![2]
    );
}

#[test]
fn save_to_prefs_capability_overrides_overwritten() {
    let dir = TempDir::new("overrides");
    let mut f = Fixture::new(false);
    let tracker = f.create_tracker(dir.path());

    // Set an override, and save it to prefs.
    let mut capabilities = AccountCapabilities::default();
    capabilities.set_capability_override(CAN_SHOW_HISTORY_NAME, Some(Tribool::True));
    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let account_id = key_account_id("alpha");
    let account_info = AccountInfoBuilder::new(&gaia_id, &email)
        .set_account_id(&account_id)
        .set_account_capabilities(&capabilities)
        .build(&f.features);
    tracker.save_to_prefs(&account_info);

    // It is loaded back.
    let tracker = f.create_tracker(dir.path());
    let infos = tracker.get_accounts();
    assert_eq!(infos.len(), 1);
    assert_eq!(
        infos[0]
            .get_account_capabilities()
            .can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::True
    );

    // Clear the overrides by saving the account without them.
    let account_info_updated = AccountInfoBuilder::new(&gaia_id, &email)
        .set_account_id(&account_id)
        .set_account_capabilities(&AccountCapabilities::default())
        .build(&f.features);
    tracker.save_to_prefs(&account_info_updated);

    let tracker = f.create_tracker(dir.path());
    let infos = tracker.get_accounts();
    assert_eq!(infos.len(), 1);
    assert_eq!(
        infos[0]
            .get_account_capabilities()
            .can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::Unknown
    );
    f.delete_tracker();
}

#[test]
fn migrate_count_of_loaded_accounts_two_accounts() {
    let mut f = Fixture::new(true);
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", key_gaia_id("alpha").as_str()),
        ]),
    );
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("beta")),
            ("email", &key_email("beta")),
            ("gaia", key_gaia_id("beta").as_str()),
        ]),
    );
    f.start_histogram_tester();
    f.reset_tracker();
    assert_eq!(
        f.histograms
            .samples("Signin.AccountTracker.CountOfLoadedAccounts"),
        vec![2]
    );
}

#[test]
fn migrate_count_of_loaded_accounts_two_accounts_one_invalid() {
    let mut f = Fixture::new(true);
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("alpha")),
            ("email", &key_email("alpha")),
            ("gaia", key_gaia_id("alpha").as_str()),
        ]),
    );
    // Invalid: the account ID is a non-canonical version of the email.
    append_to_prefs(
        &f.prefs,
        account_dict(&[
            ("account_id", &key_email("foo.bar")),
            ("email", &key_email("foo.bar")),
            ("gaia", key_gaia_id("foo.bar").as_str()),
        ]),
    );
    f.start_histogram_tester();
    f.reset_tracker();
    assert_eq!(
        f.histograms
            .samples("Signin.AccountTracker.CountOfLoadedAccounts"),
        vec![1]
    );
}

#[test]
fn remove_account_during_set_capability_override() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let account_id = key_account_id("alpha");
    tracker.seed_account_info_from_gaia_id_and_email(
        &key_gaia_id("alpha"),
        &key_email("alpha"),
        None,
    );
    test_remove_account_during_update(&mut f, "alpha", |f| {
        f.tracker().set_capability_override(
            &account_id,
            CAN_SHOW_HISTORY_NAME,
            Some(Tribool::True),
        );
    });
}

#[test]
fn remove_account_during_set_is_child_account() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let account_id = key_account_id("alpha");
    tracker.seed_account_info_from_gaia_id_and_email(
        &key_gaia_id("alpha"),
        &key_email("alpha"),
        None,
    );
    test_remove_account_during_update(&mut f, "alpha", |f| {
        f.tracker().set_is_child_account(&account_id, true);
    });
}

#[test]
fn remove_account_during_set_is_advanced_protection_account() {
    let mut f = Fixture::new(false);
    let tracker = f.reset_tracker();
    let account_id = key_account_id("alpha");
    tracker.seed_account_info_from_gaia_id_and_email(
        &key_gaia_id("alpha"),
        &key_email("alpha"),
        None,
    );
    test_remove_account_during_update(&mut f, "alpha", |f| {
        f.tracker()
            .set_is_advanced_protection_account(&account_id, true);
    });
}

#[test]
fn remove_account_during_seed_with_avatar_image() {
    let dir = TempDir::new("remove-during-seed");
    let mut f = Fixture::new(false);
    f.create_tracker(dir.path());
    let gaia_id = key_gaia_id("alpha");
    let email = key_email("alpha");
    let account_id = key_account_id("alpha");
    let image_url = key_picture_url_with_size("alpha");
    let seed_info = AccountInfoBuilder::new(&gaia_id, &email)
        .set_full_name(&key_full_name("alpha"))
        .set_avatar_url(&key_picture_url("alpha"))
        .set_last_downloaded_avatar_url_with_size(&image_url)
        .set_avatar_image(&create_image(24))
        .build(&f.features);
    test_remove_account_during_update(&mut f, "alpha", |f| {
        f.tracker().seed_account_info(seed_info.clone());
    });

    // The queued replies do not bring the account back, or its image.
    f.run_until_idle();
    assert!(f.tracker().get_accounts().is_empty());
    assert!(f.prefs.get_list(pref_names::ACCOUNT_INFO).is_empty());
    assert!(!f.tracker().get_image_path_for(account_id.as_str()).exists());
    f.delete_tracker();
}
