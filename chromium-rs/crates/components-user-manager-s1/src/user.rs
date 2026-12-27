// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/user_manager/user.h` and `user.cc`: a user of the device, with
//! its type, its profile preferences, its image and its affiliation.
//!
//! The C++ class has private constructors and setters that its friends call.
//! Those friends (`UserManagerImpl`, `UserImageManagerImpl` and the others)
//! are in other crates, so the setters are `pub` here. The `UserManager`
//! that owns the users is a trait in [`crate::user_manager`].
//!
//! Where the C++ reads the user data directory (`ash::DIR_USER_DATA`) or a
//! histogram, the Rust takes it as a parameter: [`User::get_path`] takes the
//! directory, and [`User::set_type`] takes the [`Histograms`] to record in.
//! The C++ `ash::prefs` names and the `GURL` and `ImageSkia` types come from
//! their crates.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use ash_constants_s2::ash_pref_names::{
    ALLOW_SCREEN_LOCK, LOGIN_EXTENSION_API_CAN_LOCK_MANAGED_GUEST_SESSION,
};
use chromium_base::metrics::Histograms;
use components_prefs_s2::pref_service::PrefService;
use ui_gfx_s1::image_skia::ImageSkia;
use url_s2::gurl::GURL;

use crate::account_id::AccountId;
use crate::user_image::{ImageFormat, UserImage};
use crate::user_type::UserType;

/// The directory name prefix of a user: `u-`.
const USER_DIR_PREFIX: &str = "u-";
/// The directory name of the legacy user, which is used as is.
const LEGACY_USER_DIR_NAME: &str = "user";
/// The directory name of the test user, which is used as is.
const TEST_USER_DIR_NAME: &str = "test-user";

/// `User::OAuthTokenStatus`. The discriminants are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum OAuthTokenStatus {
    #[default]
    Unknown = 0,
    Oauth2TokenStatusInvalid = 3,
    Oauth2TokenStatusValid = 4,
}

/// `UserChangeHistogram`: the values of the `UserManager.UserTypeChanged`
/// histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserTypeChangeHistogram {
    UnknownFatal = 0,
    RegularToChild = 1,
    ChildToRegular = 2,
}

/// The name of the histogram that [`User::set_type`] records to.
const USER_TYPE_CHANGED_HISTOGRAM: &str = "UserManager.UserTypeChanged";

/// Makes the stub image of a kiosk or guest user. The C++
/// `UserImage::CreateStub()` loads `IDR_LOGIN_DEFAULT_USER` from the resource
/// bundle, which is not ported, so the caller supplies it.
pub trait StubUserImage {
    /// `UserImage::CreateStub()`.
    fn create_stub(&self) -> UserImage;
}

/// The name of a user from its email: the part before the `@`, or the whole
/// email when there is no `@` or the `@` is the first character.
fn get_user_name(email: &str) -> &str {
    match email.find('@') {
        Some(i) if i != 0 => &email[..i],
        _ => email,
    }
}

/// `user_manager::User`.
pub struct User {
    account_id: AccountId,
    type_: UserType,
    display_name: Vec<u16>,
    given_name: Vec<u16>,
    display_email: String,
    using_saml: bool,
    user_image: UserImage,
    oauth_token_status: OAuthTokenStatus,
    force_online_signin: bool,
    account_locale: Option<String>,
    username_hash: String,
    image_index: i32,
    image_is_stub: bool,
    image_is_loading: bool,
    is_logged_in: bool,
    is_active: bool,
    profile_is_created: bool,
    profile_prefs: Option<Rc<PrefService>>,
    is_affiliated: Option<bool>,
    is_managed: Option<bool>,
    on_profile_created_observers: Vec<Box<dyn FnOnce()>>,
    on_affiliation_set_callbacks: Vec<Box<dyn FnOnce(bool)>>,
}

/// `user_manager::UserList`: users that are owned elsewhere.
pub type UserList<'a> = Vec<&'a User>;

impl User {
    /// `User::TypeHasGaiaAccount()`.
    pub fn type_has_gaia_account(user_type: UserType) -> bool {
        user_type == UserType::Regular || user_type == UserType::Child
    }

    /// `User::TypeIsKiosk()`.
    pub fn type_is_kiosk(user_type: UserType) -> bool {
        matches!(
            user_type,
            UserType::KioskChromeApp
                | UserType::KioskWebApp
                | UserType::KioskIwa
                | UserType::KioskArcvmApp
        )
    }

    /// `User::User(account_id, type)`. The kiosk and guest types take their
    /// image from `stub`, as in the C++ `UserImage::CreateStub()`. The other
    /// types take a default image and do not need `stub`.
    ///
    /// # Panics
    ///
    /// Panics if `user_type` is a kiosk or guest type and `stub` is `None`.
    pub fn new(
        account_id: &AccountId,
        user_type: UserType,
        stub: Option<&dyn StubUserImage>,
    ) -> User {
        let mut user = User {
            account_id: account_id.clone(),
            type_: user_type,
            display_name: Vec::new(),
            given_name: Vec::new(),
            display_email: String::new(),
            using_saml: false,
            user_image: UserImage::default(),
            oauth_token_status: OAuthTokenStatus::Unknown,
            force_online_signin: false,
            account_locale: None,
            username_hash: String::new(),
            image_index: crate::user_image::Type::INVALID,
            image_is_stub: false,
            image_is_loading: false,
            is_logged_in: false,
            is_active: false,
            profile_is_created: false,
            profile_prefs: None,
            is_affiliated: None,
            is_managed: None,
            on_profile_created_observers: Vec::new(),
            on_affiliation_set_callbacks: Vec::new(),
        };
        match user_type {
            UserType::Regular
            | UserType::Child
            | UserType::KioskChromeApp
            | UserType::KioskWebApp
            | UserType::KioskIwa
            | UserType::KioskArcvmApp => {
                user.set_display_email(account_id.get_user_email());
            }
            UserType::Guest | UserType::PublicAccount => {}
        }
        match user_type {
            UserType::Regular | UserType::Child | UserType::PublicAccount => {
                user.user_image = UserImage::default();
            }
            UserType::KioskChromeApp
            | UserType::KioskWebApp
            | UserType::KioskIwa
            | UserType::Guest
            | UserType::KioskArcvmApp => {
                let Some(stub) = stub else {
                    panic!("a stub image is needed for user type {user_type:?}");
                };
                user.user_image = stub.create_stub();
                user.image_index = crate::user_image::Type::INVALID;
                user.image_is_stub = true;
                user.image_is_loading = false;
            }
        }
        if user.is_device_local_account() {
            user.is_managed = Some(true);
            user.is_affiliated = Some(true);
        }
        user
    }

    /// `User::GetDisplayEmail()`.
    pub fn get_display_email(&self) -> String {
        self.display_email()
    }

    /// `User::GetDisplayName()`: the display name, or the account name when
    /// there is no display name.
    pub fn get_display_name(&self) -> Vec<u16> {
        if self.display_name.is_empty() {
            self.get_account_name(true).encode_utf16().collect()
        } else {
            self.display_name.clone()
        }
    }

    /// `User::GetGivenName()`.
    pub fn get_given_name(&self) -> Vec<u16> {
        self.given_name.clone()
    }

    /// `User::GetImage()`: the still frame of the user image.
    pub fn get_image(&self) -> &ImageSkia {
        self.user_image.image()
    }

    /// `User::GetAccountId()`.
    pub fn get_account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// `User::GetType()`.
    pub fn get_type(&self) -> UserType {
        self.type_
    }

    /// `User::HasGaiaAccount()`: true for the regular and child types.
    pub fn has_gaia_account_by_type(&self) -> bool {
        Self::type_has_gaia_account(self.get_type())
    }

    /// `User::IsChild()`.
    pub fn is_child(&self) -> bool {
        self.get_type() == UserType::Child
    }

    /// `User::display_email()`.
    pub fn display_email(&self) -> String {
        self.display_email.clone()
    }

    /// `User::is_managed()`: `None` until the policy status is known.
    pub fn is_managed(&self) -> Option<bool> {
        self.is_managed
    }

    /// `User::is_affiliated()`: `None` until the policy status is known.
    pub fn is_affiliated(&self) -> Option<bool> {
        self.is_affiliated
    }

    /// `User::IsAffiliated()`: the affiliation, or false when it is not known.
    pub fn is_affiliated_or_false(&self) -> bool {
        self.is_affiliated.unwrap_or(false)
    }

    /// `User::IsAffiliatedAsync()`: runs `callback` now if the affiliation is
    /// known, or when it is set by [`User::set_user_policy_status`].
    pub fn is_affiliated_async(&mut self, callback: Box<dyn FnOnce(bool)>) {
        match self.is_affiliated {
            Some(affiliated) => callback(affiliated),
            None => self.on_affiliation_set_callbacks.push(callback),
        }
    }

    /// `User::IsDeviceLocalAccount()`: the public, kiosk types.
    pub fn is_device_local_account(&self) -> bool {
        match self.type_ {
            UserType::Regular | UserType::Child | UserType::Guest => false,
            UserType::PublicAccount
            | UserType::KioskChromeApp
            | UserType::KioskWebApp
            | UserType::KioskIwa
            | UserType::KioskArcvmApp => true,
        }
    }

    /// `User::IsKioskType()`.
    pub fn is_kiosk_type(&self) -> bool {
        Self::type_is_kiosk(self.get_type())
    }

    /// `User::GetProfilePrefs()`: the profile preferences, once set.
    pub fn get_profile_prefs(&self) -> Option<&PrefService> {
        self.profile_prefs.as_deref()
    }

    /// `User::display_name()`.
    pub fn display_name(&self) -> &[u16] {
        &self.display_name
    }

    /// `User::using_saml()`.
    pub fn using_saml(&self) -> bool {
        self.using_saml
    }

    /// `User::GetAccountName()`: the part of the email before the `@`. With
    /// `use_display_email`, the display email is used when it is set.
    pub fn get_account_name(&self, use_display_email: bool) -> String {
        if use_display_email && !self.display_email.is_empty() {
            get_user_name(&self.display_email).to_owned()
        } else {
            get_user_name(self.account_id.get_user_email()).to_owned()
        }
    }

    /// `User::GetAccountLocale()`.
    pub fn get_account_locale(&self) -> Option<&str> {
        self.account_locale.as_deref()
    }

    /// `User::CanLock()`.
    pub fn can_lock(&self) -> bool {
        match self.type_ {
            UserType::Regular | UserType::Child => {
                if self.profile_prefs.is_none() {
                    return false;
                }
            }
            UserType::KioskChromeApp
            | UserType::KioskWebApp
            | UserType::KioskIwa
            | UserType::Guest
            | UserType::KioskArcvmApp => return false,
            UserType::PublicAccount => {
                let Some(prefs) = self.profile_prefs.as_deref() else {
                    return false;
                };
                if !prefs.get_boolean(LOGIN_EXTENSION_API_CAN_LOCK_MANAGED_GUEST_SESSION) {
                    return false;
                }
            }
        }
        // The profile preferences are set for every type that gets here.
        match self.profile_prefs.as_deref() {
            Some(prefs) => prefs.get_boolean(ALLOW_SCREEN_LOCK),
            None => false,
        }
    }

    /// `User::image_index()`.
    pub fn image_index(&self) -> i32 {
        self.image_index
    }

    /// `User::has_image_bytes()`.
    pub fn has_image_bytes(&self) -> bool {
        self.user_image.has_image_bytes()
    }

    /// `User::image_bytes()`.
    pub fn image_bytes(&self) -> Option<Rc<Vec<u8>>> {
        self.user_image.image_bytes()
    }

    /// `User::image_format()`.
    pub fn image_format(&self) -> ImageFormat {
        self.user_image.image_format()
    }

    /// `User::image_is_safe_format()`.
    pub fn image_is_safe_format(&self) -> bool {
        self.user_image.is_safe_format()
    }

    /// `User::image_url()`.
    pub fn image_url(&self) -> GURL {
        self.user_image.url()
    }

    /// `User::image_is_stub()`.
    pub fn image_is_stub(&self) -> bool {
        self.image_is_stub
    }

    /// `User::image_is_loading()`.
    pub fn image_is_loading(&self) -> bool {
        self.image_is_loading
    }

    /// `User::oauth_token_status()`.
    pub fn oauth_token_status(&self) -> OAuthTokenStatus {
        self.oauth_token_status
    }

    /// `User::force_online_signin()`.
    pub fn force_online_signin(&self) -> bool {
        self.force_online_signin
    }

    /// `User::username_hash()`: empty until the home directory is mounted.
    pub fn username_hash(&self) -> &str {
        &self.username_hash
    }

    /// `User::GetPath()`: the home directory of the user under
    /// `user_data_dir` (`ash::DIR_USER_DATA`), or `None` before the username
    /// hash is set.
    pub fn get_path(&self, user_data_dir: &Path) -> Option<PathBuf> {
        if self.username_hash.is_empty() {
            return None;
        }
        Some(user_data_dir.join(Self::get_dir_name(&self.username_hash)))
    }

    /// `User::GetDirName()`: the directory name of a username hash. The legacy
    /// and test names are used as they are.
    ///
    /// # Panics
    ///
    /// Panics if `username_hash` is empty (`CHECK`).
    pub fn get_dir_name(username_hash: &str) -> String {
        assert!(!username_hash.is_empty(), "username hash must not be empty");
        let add_prefix =
            username_hash != LEGACY_USER_DIR_NAME && username_hash != TEST_USER_DIR_NAME;
        if add_prefix {
            format!("{USER_DIR_PREFIX}{username_hash}")
        } else {
            username_hash.to_owned()
        }
    }

    /// `User::is_logged_in()`.
    pub fn is_logged_in(&self) -> bool {
        self.is_logged_in
    }

    /// `User::is_active()`.
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// `User::is_profile_created()`.
    pub fn is_profile_created(&self) -> bool {
        self.profile_is_created
    }

    /// `User::has_gaia_account()` (the lowercase C++ method, which switches on
    /// the type). It agrees with [`User::has_gaia_account_by_type`].
    pub fn has_gaia_account(&self) -> bool {
        match self.get_type() {
            UserType::Regular | UserType::Child => true,
            UserType::Guest
            | UserType::PublicAccount
            | UserType::KioskChromeApp
            | UserType::KioskWebApp
            | UserType::KioskIwa
            | UserType::KioskArcvmApp => false,
        }
    }

    /// `User::CreatePublicAccountUserForTesting()`.
    pub fn create_public_account_user_for_testing(account_id: &AccountId) -> User {
        Self::create_public_account_user(account_id, false)
    }

    /// `User::CreatePublicAccountUserForTestingWithSAML()`.
    pub fn create_public_account_user_for_testing_with_saml(account_id: &AccountId) -> User {
        Self::create_public_account_user(account_id, true)
    }

    /// `User::CreateRegularUserForTesting()`: a regular user with a default
    /// image at index 0.
    pub fn create_regular_user_for_testing(account_id: &AccountId) -> User {
        let mut user = Self::create_regular_user(account_id, UserType::Regular);
        user.set_image(UserImage::default(), 0);
        user
    }

    /// `User::AddProfileCreatedObserver()`: runs `on_profile_created` now if
    /// the profile is created, or when it is.
    pub fn add_profile_created_observer(&mut self, on_profile_created: Box<dyn FnOnce()>) {
        if self.profile_is_created {
            on_profile_created();
        } else {
            self.on_profile_created_observers.push(on_profile_created);
        }
    }

    /// `User::CreateRegularUser()`.
    ///
    /// # Panics
    ///
    /// Panics if `user_type` is neither regular nor child (`CHECK`).
    pub fn create_regular_user(account_id: &AccountId, user_type: UserType) -> User {
        assert!(
            user_type == UserType::Regular || user_type == UserType::Child,
            "Invalid user type {user_type:?}"
        );
        User::new(account_id, user_type, None)
    }

    /// `User::CreateGuestUser()`.
    pub fn create_guest_user(guest_account_id: &AccountId, stub: &dyn StubUserImage) -> User {
        User::new(guest_account_id, UserType::Guest, Some(stub))
    }

    /// `User::CreateKioskChromeAppUser()`.
    pub fn create_kiosk_chrome_app_user(
        kiosk_app_account_id: &AccountId,
        stub: &dyn StubUserImage,
    ) -> User {
        User::new(kiosk_app_account_id, UserType::KioskChromeApp, Some(stub))
    }

    /// `User::CreateKioskWebAppUser()`.
    pub fn create_kiosk_web_app_user(
        web_kiosk_account_id: &AccountId,
        stub: &dyn StubUserImage,
    ) -> User {
        User::new(web_kiosk_account_id, UserType::KioskWebApp, Some(stub))
    }

    /// `User::CreateKioskIwaUser()`.
    pub fn create_kiosk_iwa_user(
        kiosk_iwa_account_id: &AccountId,
        stub: &dyn StubUserImage,
    ) -> User {
        User::new(kiosk_iwa_account_id, UserType::KioskIwa, Some(stub))
    }

    /// `User::CreateKioskArcvmAppUser()`.
    pub fn create_kiosk_arcvm_app_user(
        arcvm_kiosk_account_id: &AccountId,
        stub: &dyn StubUserImage,
    ) -> User {
        User::new(arcvm_kiosk_account_id, UserType::KioskArcvmApp, Some(stub))
    }

    /// `User::CreatePublicAccountUser()`.
    pub fn create_public_account_user(account_id: &AccountId, is_using_saml: bool) -> User {
        let mut user = User::new(account_id, UserType::PublicAccount, None);
        user.set_using_saml(is_using_saml);
        user
    }

    /// `User::SetAccountLocale()`.
    pub fn set_account_locale(&mut self, resolved_account_locale: &str) {
        self.account_locale = Some(resolved_account_locale.to_owned());
    }

    /// `User::SetImage()`: a user image that is not a stub.
    pub fn set_image(&mut self, user_image: UserImage, image_index: i32) {
        self.user_image = user_image;
        self.image_index = image_index;
        self.image_is_stub = false;
        self.image_is_loading = false;
    }

    /// `User::SetImageURL()`.
    pub fn set_image_url(&mut self, image_url: GURL) {
        self.user_image.set_url(image_url);
    }

    /// `User::SetType()`. Only regular and child users change type, and a
    /// change is recorded in `UserManager.UserTypeChanged`.
    ///
    /// # Panics
    ///
    /// Panics on any other change (`LOG(FATAL)`).
    pub fn set_type(&mut self, new_type: UserType, histograms: &Histograms) {
        let is_account_type = |t: UserType| t == UserType::Child || t == UserType::Regular;
        if is_account_type(self.type_) && is_account_type(new_type) {
            if self.type_ == new_type {
                return;
            }
            self.type_ = new_type;
            let value = if new_type == UserType::Child {
                UserTypeChangeHistogram::RegularToChild
            } else {
                UserTypeChangeHistogram::ChildToRegular
            };
            histograms.record(USER_TYPE_CHANGED_HISTOGRAM, value as i64);
            return;
        }
        histograms.record(
            USER_TYPE_CHANGED_HISTOGRAM,
            UserTypeChangeHistogram::UnknownFatal as i64,
        );
        panic!(
            "Unsupported user type change {:?}=>{:?}",
            self.type_, new_type
        );
    }

    /// `User::SetStubImage()`.
    pub fn set_stub_image(
        &mut self,
        stub_user_image: UserImage,
        image_index: i32,
        is_loading: bool,
    ) {
        self.user_image = stub_user_image;
        self.image_index = image_index;
        self.image_is_stub = true;
        self.image_is_loading = is_loading;
    }

    /// `User::set_display_name()`.
    pub fn set_display_name(&mut self, display_name: &[u16]) {
        self.display_name = display_name.to_vec();
    }

    /// `User::set_given_name()`.
    pub fn set_given_name(&mut self, given_name: &[u16]) {
        self.given_name = given_name.to_vec();
    }

    /// `User::set_display_email()`.
    pub fn set_display_email(&mut self, display_email: &str) {
        self.display_email = display_email.to_owned();
    }

    /// `User::set_using_saml()`.
    pub fn set_using_saml(&mut self, using_saml: bool) {
        self.using_saml = using_saml;
    }

    /// `User::user_image()`.
    pub fn user_image(&self) -> &UserImage {
        &self.user_image
    }

    /// `User::set_oauth_token_status()`.
    pub fn set_oauth_token_status(&mut self, status: OAuthTokenStatus) {
        self.oauth_token_status = status;
    }

    /// `User::set_force_online_signin()`.
    pub fn set_force_online_signin(&mut self, force_online_signin: bool) {
        self.force_online_signin = force_online_signin;
    }

    /// `User::set_username_hash()`.
    pub fn set_username_hash(&mut self, username_hash: &str) {
        self.username_hash = username_hash.to_owned();
    }

    /// `User::set_is_logged_in()`.
    pub fn set_is_logged_in(&mut self, is_logged_in: bool) {
        self.is_logged_in = is_logged_in;
    }

    /// `User::set_is_active()`.
    pub fn set_is_active(&mut self, is_active: bool) {
        self.is_active = is_active;
    }

    /// `User::SetProfileIsCreated()`: marks the profile as created and runs
    /// the observers that wait for it, in the order they were added.
    pub fn set_profile_is_created(&mut self) {
        self.profile_is_created = true;
        // Take the list first so that an observer that adds another one does
        // not change the list while it is run.
        let observers = std::mem::take(&mut self.on_profile_created_observers);
        for callback in observers {
            callback();
        }
    }

    /// `User::SetProfilePrefs()`.
    pub fn set_profile_prefs(&mut self, prefs: Option<Rc<PrefService>>) {
        self.profile_prefs = prefs;
    }

    /// `User::SetUserPolicyStatus()`: records the policy status and runs the
    /// callbacks that wait for the affiliation.
    ///
    /// # Panics
    ///
    /// Panics on a device local account (`CHECK`).
    pub fn set_user_policy_status(&mut self, is_managed: bool, is_affiliated: bool) {
        assert!(!self.is_device_local_account());
        self.is_managed = Some(is_managed);
        self.is_affiliated = Some(is_affiliated);
        let callbacks = std::mem::take(&mut self.on_affiliation_set_callbacks);
        for callback in callbacks {
            callback(is_affiliated);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    const EMAIL: &str = "email@example.com";

    /// A stub image for the kiosk and guest types. The tests do not look at
    /// its pixels.
    struct TestStub;

    impl StubUserImage for TestStub {
        fn create_stub(&self) -> UserImage {
            UserImage::default()
        }
    }

    fn account_id() -> AccountId {
        AccountId::from_user_email_gaia_id(EMAIL, GaiaId::new("fake_gaia_id".to_owned()))
    }

    #[test]
    fn device_local_account_affiliation() {
        let account_id = account_id();
        let stub = TestStub;

        let kiosk_user = User::create_kiosk_chrome_app_user(&account_id, &stub);
        assert!(kiosk_user.is_affiliated_or_false());

        let public_session_user = User::create_public_account_user(&account_id, false);
        assert!(public_session_user.is_affiliated_or_false());

        let web_kiosk_user = User::create_kiosk_web_app_user(&account_id, &stub);
        assert!(web_kiosk_user.is_affiliated_or_false());

        let arcvm_kiosk_user = User::create_kiosk_arcvm_app_user(&account_id, &stub);
        assert!(arcvm_kiosk_user.is_affiliated_or_false());
        assert_eq!(arcvm_kiosk_user.is_affiliated(), Some(true));

        let regular_user = User::create_regular_user(&account_id, UserType::Regular);
        assert!(!regular_user.is_affiliated_or_false());
        assert_eq!(regular_user.is_affiliated(), None);
    }

    #[test]
    fn get_dir_name() {
        // Regular case.
        assert_eq!(User::get_dir_name("abcde123456"), "u-abcde123456");
        // Special cases for stub users, which are used as is.
        assert_eq!(User::get_dir_name("user"), "user");
        assert_eq!(User::get_dir_name("test-user"), "test-user");
    }

    #[test]
    #[should_panic]
    fn get_dir_name_with_empty_hash() {
        User::get_dir_name("");
    }

    #[test]
    fn get_path() {
        let account_id = account_id();
        let user_data_dir = Path::new("/user-data");
        let mut user = User::create_regular_user(&account_id, UserType::Regular);

        // The username hash is not set before the user's home directory is
        // mounted.
        assert!(user.username_hash().is_empty());
        assert_eq!(user.get_path(user_data_dir), None);

        user.set_username_hash("fake-username-hash");
        assert!(!user.username_hash().is_empty());
        assert_eq!(
            user.get_path(user_data_dir),
            Some(PathBuf::from("/user-data/u-fake-username-hash"))
        );
    }

    #[test]
    fn unmanaged_user_affiliation() {
        let account_id = account_id();
        let mut user = User::create_regular_user_for_testing(&account_id);

        assert_eq!(user.is_affiliated(), None);
        assert!(!user.is_affiliated_or_false());

        user.set_user_policy_status(false, false);
        assert_eq!(user.is_affiliated(), Some(false));
        assert!(!user.is_affiliated_or_false());
    }

    #[test]
    fn managed_user_affiliation_transition() {
        let account_id = account_id();
        let mut user = User::create_regular_user_for_testing(&account_id);

        assert_eq!(user.is_affiliated(), None);
        assert!(!user.is_affiliated_or_false());

        user.set_user_policy_status(true, false);
        assert_eq!(user.is_affiliated(), Some(false));
        assert!(!user.is_affiliated_or_false());

        user.set_user_policy_status(true, true);
        assert_eq!(user.is_affiliated(), Some(true));
        assert!(user.is_affiliated_or_false());
    }
}
