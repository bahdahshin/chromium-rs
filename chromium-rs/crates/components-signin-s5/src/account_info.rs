// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/account_info.{h,cc}`:
//! [`CoreAccountInfo`], [`AccountInfo`] and [`AccountInfoBuilder`].
//!
//! The C++ `AccountCapabilities` (`account_capabilities.h`) has no crate yet.
//! [`AccountInfo`] is generic over the [`AccountCapabilitiesApi`] trait, which
//! has the methods that `AccountInfo` calls. The Android JNI conversions and
//! `operator==` on `AccountInfo`, which is deleted in C++, are not ported.
//!
//! The feature `GaiaAccountIdEnforcement` is read from a [`FeatureList`]
//! that the caller passes, since the C++ feature list is global.

use std::fmt;

use chromium_base::feature::FeatureList;
use components_metrics_s2::signin_constants::NO_HOSTED_DOMAIN_FOUND;
use components_signin_s1::tribool::{tribool_from_bool, Tribool};
use components_signin_s2::signin_metrics::AccessPoint;
use components_signin_s3::signin_switches::GAIA_ACCOUNT_ID_ENFORCEMENT;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::are_emails_same;
use google_apis_gaia_s1::gaia_id::GaiaId;
use ui_gfx_s1::image::Image;

/// `kNoPictureURLFound`: the picture URL that means "no picture was found".
pub const NO_PICTURE_URL_FOUND: &str = "NO_PICTURE_URL";

/// The part of `AccountCapabilities` that [`AccountInfo`] uses.
pub trait AccountCapabilitiesApi: Clone + Default {
    /// `AccountCapabilities::UpdateWith`: copies the capabilities that `other`
    /// has and this does not. Returns true when something changed.
    fn update_with(&mut self, other: &Self) -> bool;

    /// `AccountCapabilities::is_subject_to_enterprise_features`.
    fn is_subject_to_enterprise_features(&self) -> Tribool;

    /// `AccountCapabilities::can_use_edu_features`.
    fn can_use_edu_features(&self) -> Tribool;

    /// `AccountCapabilities::can_have_email_address_displayed`.
    fn can_have_email_address_displayed(&self) -> Tribool;
}

/// `CoreAccountInfo`: the account ID, Gaia ID, email and advanced protection
/// status of an account.
#[derive(Clone, Debug, Default)]
pub struct CoreAccountInfo {
    pub account_id: CoreAccountId,
    pub gaia: GaiaId,
    pub email: String,
    pub is_under_advanced_protection: bool,
}

impl CoreAccountInfo {
    /// `CoreAccountInfo::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.account_id.empty() && self.email.is_empty() && self.gaia.empty()
    }
}

/// `operator==(const CoreAccountInfo&, const CoreAccountInfo&)`. The emails are
/// compared with `gaia::AreEmailsSame`.
impl PartialEq for CoreAccountInfo {
    fn eq(&self, other: &Self) -> bool {
        self.account_id == other.account_id
            && self.gaia == other.gaia
            && are_emails_same(&self.email, &other.email)
            && self.is_under_advanced_protection == other.is_under_advanced_protection
    }
}

/// `operator<<(std::ostream&, const CoreAccountInfo&)`.
impl fmt::Display for CoreAccountInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "account_id: {}, gaia: {}, email: {}, adv_prot: {}",
            self.account_id.as_str(),
            self.gaia.as_str(),
            self.email,
            self.is_under_advanced_protection
        )
    }
}

/// `UpdateField` for a string. An empty or default value does not update.
fn update_string_field(field: &mut String, new_value: &str, default_value: Option<&str>) -> bool {
    if field == new_value || new_value.is_empty() {
        return false;
    }
    if !field.is_empty() && default_value == Some(new_value) {
        return false;
    }
    *field = new_value.to_owned();
    true
}

/// `UpdateField` for a Gaia ID. An empty value does not update.
fn update_gaia_id_field(field: &mut GaiaId, new_value: &GaiaId) -> bool {
    if field == new_value || new_value.empty() {
        return false;
    }
    *field = new_value.clone();
    true
}

/// `UpdateField` for a value with a default: a value equal to the default does
/// not update.
fn update_field<T: PartialEq>(field: &mut T, new_value: T, default_value: T) -> bool {
    if *field == new_value || new_value == default_value {
        return false;
    }
    *field = new_value;
    true
}

/// `AccountInfo`: everything known about a signed-in account.
#[derive(Clone)]
pub struct AccountInfo<C: AccountCapabilitiesApi> {
    core_account_info: CoreAccountInfo,
    full_name: String,
    given_name: String,
    hosted_domain: String,
    picture_url: String,
    locale: String,
    last_downloaded_image_url_with_size: String,
    is_child_account: Tribool,
    capabilities: C,
    account_image: Image,
    access_point: Option<AccessPoint>,
}

impl<C: AccountCapabilitiesApi> Default for AccountInfo<C> {
    /// `AccountInfo()`: the child account status is unknown.
    fn default() -> Self {
        Self {
            core_account_info: CoreAccountInfo::default(),
            full_name: String::new(),
            given_name: String::new(),
            hosted_domain: String::new(),
            picture_url: String::new(),
            locale: String::new(),
            last_downloaded_image_url_with_size: String::new(),
            is_child_account: Tribool::Unknown,
            capabilities: C::default(),
            account_image: Image::default(),
            access_point: None,
        }
    }
}

impl<C: AccountCapabilitiesApi> AccountInfo<C> {
    /// `AccountInfo::GetCoreAccountInfo`.
    pub fn get_core_account_info(&self) -> &CoreAccountInfo {
        &self.core_account_info
    }

    /// `AccountInfo::GetAccountId`.
    pub fn get_account_id(&self) -> &CoreAccountId {
        &self.core_account_info.account_id
    }

    /// `AccountInfo::GetGaiaId`.
    pub fn get_gaia_id(&self) -> &GaiaId {
        &self.core_account_info.gaia
    }

    /// `AccountInfo::GetEmail`.
    pub fn get_email(&self) -> &str {
        &self.core_account_info.email
    }

    /// `AccountInfo::IsUnderAdvancedProtection`.
    pub fn is_under_advanced_protection(&self) -> bool {
        self.core_account_info.is_under_advanced_protection
    }

    /// `AccountInfo::GetFullName`: `None` when empty.
    pub fn get_full_name(&self) -> Option<&str> {
        non_empty(&self.full_name)
    }

    /// `AccountInfo::GetGivenName`: `None` when empty.
    pub fn get_given_name(&self) -> Option<&str> {
        non_empty(&self.given_name)
    }

    /// `AccountInfo::GetHostedDomain`. `None` when unknown. The "no hosted
    /// domain" value gives `Some("")`.
    pub fn get_hosted_domain(&self) -> Option<&str> {
        if self.hosted_domain.is_empty() {
            return None;
        }
        if self.hosted_domain == NO_HOSTED_DOMAIN_FOUND {
            return Some("");
        }
        Some(&self.hosted_domain)
    }

    /// `AccountInfo::GetAvatarUrl`. `None` when unknown. The "no picture"
    /// value gives `Some("")`.
    pub fn get_avatar_url(&self) -> Option<&str> {
        if self.picture_url.is_empty() {
            return None;
        }
        if self.picture_url == NO_PICTURE_URL_FOUND {
            return Some("");
        }
        Some(&self.picture_url)
    }

    /// `AccountInfo::GetLastDownloadedAvatarUrlWithSize`.
    pub fn get_last_downloaded_avatar_url_with_size(&self) -> Option<&str> {
        non_empty(&self.last_downloaded_image_url_with_size)
    }

    /// `AccountInfo::GetAvatarImage`: `None` when the image is empty.
    pub fn get_avatar_image(&self) -> Option<Image> {
        if self.account_image.is_empty() {
            return None;
        }
        Some(self.account_image.clone())
    }

    /// `AccountInfo::GetLastAuthenticationAccessPoint`.
    pub fn get_last_authentication_access_point(&self) -> Option<AccessPoint> {
        self.access_point
    }

    /// `AccountInfo::GetAccountCapabilities`.
    pub fn get_account_capabilities(&self) -> &C {
        &self.capabilities
    }

    /// `AccountInfo::IsChildAccount`.
    pub fn is_child_account(&self) -> Tribool {
        self.is_child_account
    }

    /// `AccountInfo::GetLocale`: `None` when empty.
    pub fn get_locale(&self) -> Option<&str> {
        non_empty(&self.locale)
    }

    /// `AccountInfo::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.core_account_info.is_empty()
            && self.hosted_domain.is_empty()
            && self.full_name.is_empty()
            && self.given_name.is_empty()
            && self.locale.is_empty()
            && self.picture_url.is_empty()
    }

    /// `AccountInfo::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.core_account_info.account_id.empty()
            && !self.core_account_info.email.is_empty()
            && !self.core_account_info.gaia.empty()
            && !self.hosted_domain.is_empty()
            && !self.full_name.is_empty()
            && !self.given_name.is_empty()
            && !self.picture_url.is_empty()
    }

    /// `AccountInfo::UpdateWith`: copies the fields of `other` that are known
    /// and differ. Only accounts with the same account ID are updated. Returns
    /// true when something changed.
    pub fn update_with(&mut self, other: &AccountInfo<C>) -> bool {
        if self.core_account_info.account_id != other.core_account_info.account_id {
            // Only updates with a compatible AccountInfo.
            return false;
        }
        let mut modified = false;
        modified |= update_gaia_id_field(
            &mut self.core_account_info.gaia,
            &other.core_account_info.gaia,
        );
        modified |= update_string_field(
            &mut self.core_account_info.email,
            &other.core_account_info.email,
            None,
        );
        modified |= update_string_field(&mut self.full_name, &other.full_name, None);
        modified |= update_string_field(&mut self.given_name, &other.given_name, None);
        modified |= update_string_field(
            &mut self.hosted_domain,
            &other.hosted_domain,
            Some(NO_HOSTED_DOMAIN_FOUND),
        );
        modified |= update_string_field(&mut self.locale, &other.locale, None);
        modified |= update_string_field(
            &mut self.picture_url,
            &other.picture_url,
            Some(NO_PICTURE_URL_FOUND),
        );
        modified |= update_field(
            &mut self.is_child_account,
            other.is_child_account,
            Tribool::Unknown,
        );
        modified |= update_field(&mut self.access_point, other.access_point, None);
        modified |= update_field(
            &mut self.core_account_info.is_under_advanced_protection,
            other.core_account_info.is_under_advanced_protection,
            false,
        );
        modified |= self.capabilities.update_with(&other.capabilities);
        modified
    }

    /// `AccountInfo::IsManaged(const std::string& hosted_domain)`.
    pub fn is_managed_domain(hosted_domain: &str) -> Tribool {
        if hosted_domain.is_empty() {
            Tribool::Unknown
        } else {
            tribool_from_bool(hosted_domain != NO_HOSTED_DOMAIN_FOUND)
        }
    }

    /// `AccountInfo::IsMemberOfFlexOrg`.
    pub fn is_member_of_flex_org(&self) -> bool {
        self.capabilities.is_subject_to_enterprise_features() == Tribool::True
            && Self::is_managed_domain(&self.hosted_domain) != Tribool::True
    }

    /// `AccountInfo::IsManaged()`.
    pub fn is_managed(&self) -> Tribool {
        Self::is_managed_domain(&self.hosted_domain)
    }

    /// `AccountInfo::CanApplyAccountLevelEnterprisePolicies`.
    pub fn can_apply_account_level_enterprise_policies(&self) -> Tribool {
        self.is_managed()
    }

    /// `AccountInfo::IsEduAccount`.
    pub fn is_edu_account(&self) -> bool {
        self.capabilities.can_use_edu_features() == Tribool::True
            && self.is_managed() == Tribool::True
    }

    /// `AccountInfo::CanHaveEmailAddressDisplayed`.
    pub fn can_have_email_address_displayed(&self) -> bool {
        matches!(
            self.capabilities.can_have_email_address_displayed(),
            Tribool::True | Tribool::Unknown
        )
    }
}

/// `operator<<(std::ostream&, const AccountInfo&)`: writes the core fields.
impl<C: AccountCapabilitiesApi> fmt::Display for AccountInfo<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.core_account_info)
    }
}

/// `Some(value)` when `value` is not empty, else `None`.
fn non_empty(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// `AccountInfo::Builder`: sets the fields of an [`AccountInfo`] and builds it.
///
/// Each constructor and [`AccountInfoBuilder::build`] takes the
/// [`FeatureList`] that the C++ reads from `base::FeatureList::IsEnabled`.
#[derive(Clone)]
pub struct AccountInfoBuilder<C: AccountCapabilitiesApi> {
    account_info: AccountInfo<C>,
}

impl<C: AccountCapabilitiesApi> AccountInfoBuilder<C> {
    /// `AccountInfo::Builder(const GaiaId&, std::string_view email)`.
    ///
    /// # Panics
    ///
    /// Panics if `gaia_id` or `email` is empty (`CHECK`).
    pub fn new(gaia_id: &GaiaId, email: &str) -> Self {
        assert!(!gaia_id.empty());
        assert!(!email.is_empty());
        let mut account_info = AccountInfo::default();
        account_info.core_account_info.gaia = gaia_id.clone();
        account_info.core_account_info.email = email.to_owned();
        Self { account_info }
    }

    /// `AccountInfo::Builder(const CoreAccountInfo&)`.
    ///
    /// # Panics
    ///
    /// Panics if `core_account_info` is empty, or if the Gaia ID must be set
    /// (`GaiaAccountIdEnforcement`) and it is empty (`CHECK`).
    pub fn from_core_account_info(
        core_account_info: &CoreAccountInfo,
        features: &FeatureList,
    ) -> Self {
        // Some flows (like `AccountFetcherService`) create `AccountInfo`
        // objects with only `account_id`, so this does not require the Gaia ID
        // and the email to be set.
        assert!(!core_account_info.is_empty());
        assert!(
            !features.is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT) || !core_account_info.gaia.empty()
        );
        Self {
            account_info: AccountInfo {
                core_account_info: core_account_info.clone(),
                ..AccountInfo::default()
            },
        }
    }

    /// `AccountInfo::Builder(const AccountInfo&)`.
    ///
    /// # Panics
    ///
    /// Panics if `account_info` is empty (`CHECK`).
    pub fn from_account_info(account_info: &AccountInfo<C>) -> Self {
        assert!(!account_info.is_empty());
        Self {
            account_info: account_info.clone(),
        }
    }

    /// `AccountInfo::Builder::CreateWithPossiblyEmptyGaiaId`.
    ///
    /// # Panics
    ///
    /// Panics if the Gaia ID is empty while `GaiaAccountIdEnforcement` is
    /// enabled, or if `email` is empty.
    pub fn create_with_possibly_empty_gaia_id(
        gaia_id: &GaiaId,
        email: &str,
        features: &FeatureList,
    ) -> Self {
        assert!(
            !gaia_id.empty() || !features.is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT),
            "Creating AccountInfo with empty GaiaId is not allowed when \
             kGaiaAccountIdEnforcement is enabled"
        );
        assert!(!email.is_empty());
        let mut builder = Self {
            account_info: AccountInfo::default(),
        };
        builder.account_info.core_account_info.gaia = gaia_id.clone();
        builder.account_info.core_account_info.email = email.to_owned();
        builder
    }

    /// `AccountInfo::Builder::CreateWithPossiblyEmptyGaiaIdAndEmail`.
    ///
    /// # Panics
    ///
    /// Panics if the Gaia ID is empty while `GaiaAccountIdEnforcement` is
    /// enabled.
    pub fn create_with_possibly_empty_gaia_id_and_email(
        gaia_id: &GaiaId,
        email: &str,
        features: &FeatureList,
    ) -> Self {
        assert!(
            !gaia_id.empty() || !features.is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT),
            "Creating AccountInfo with empty GaiaId is not allowed when \
             kGaiaAccountIdEnforcement is enabled"
        );
        let mut builder = Self {
            account_info: AccountInfo::default(),
        };
        builder.account_info.core_account_info.gaia = gaia_id.clone();
        builder.account_info.core_account_info.email = email.to_owned();
        builder
    }

    /// `AccountInfo::Builder::Build`. When `GaiaAccountIdEnforcement` is
    /// enabled, the account ID is set from the Gaia ID.
    ///
    /// # Panics
    ///
    /// Panics if the feature is enabled and the Gaia ID is empty (`CHECK`).
    pub fn build(mut self, features: &FeatureList) -> AccountInfo<C> {
        if features.is_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT) {
            assert!(!self.account_info.core_account_info.gaia.empty());
            self.account_info.core_account_info.account_id =
                CoreAccountId::from_gaia_id(&self.account_info.core_account_info.gaia);
        }
        self.account_info
    }

    /// `AccountInfo::Builder::SetEmail`.
    ///
    /// # Panics
    ///
    /// Panics if `email` is empty (`CHECK`).
    pub fn set_email(mut self, email: &str) -> Self {
        assert!(!email.is_empty());
        self.account_info.core_account_info.email = email.to_owned();
        self
    }

    /// `AccountInfo::Builder::SetAccountId`.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty (`CHECK`).
    pub fn set_account_id(mut self, account_id: &CoreAccountId) -> Self {
        assert!(!account_id.empty());
        self.account_info.core_account_info.account_id = account_id.clone();
        self
    }

    /// `AccountInfo::Builder::SetIsUnderAdvancedProtection`.
    pub fn set_is_under_advanced_protection(mut self, is_under_advanced_protection: bool) -> Self {
        self.account_info
            .core_account_info
            .is_under_advanced_protection = is_under_advanced_protection;
        self
    }

    /// `AccountInfo::Builder::SetFullName`.
    ///
    /// # Panics
    ///
    /// Panics if `full_name` is empty (`CHECK`).
    pub fn set_full_name(mut self, full_name: &str) -> Self {
        assert!(!full_name.is_empty());
        self.account_info.full_name = full_name.to_owned();
        self
    }

    /// `AccountInfo::Builder::SetGivenName`.
    ///
    /// # Panics
    ///
    /// Panics if `given_name` is empty (`CHECK`).
    pub fn set_given_name(mut self, given_name: &str) -> Self {
        assert!(!given_name.is_empty());
        self.account_info.given_name = given_name.to_owned();
        self
    }

    /// `AccountInfo::Builder::SetLastDownloadedAvatarUrlWithSize`.
    pub fn set_last_downloaded_avatar_url_with_size(mut self, avatar_url_with_size: &str) -> Self {
        self.account_info.last_downloaded_image_url_with_size = avatar_url_with_size.to_owned();
        self
    }

    /// `AccountInfo::Builder::SetAvatarImage`.
    pub fn set_avatar_image(mut self, avatar_image: &Image) -> Self {
        self.account_info.account_image = avatar_image.clone();
        self
    }

    /// `AccountInfo::Builder::SetLocale`.
    ///
    /// # Panics
    ///
    /// Panics if `locale` is empty (`CHECK`).
    pub fn set_locale(mut self, locale: &str) -> Self {
        assert!(!locale.is_empty());
        self.account_info.locale = locale.to_owned();
        self
    }

    /// `AccountInfo::Builder::SetHostedDomain`. An empty domain is stored as
    /// "no hosted domain found".
    pub fn set_hosted_domain(mut self, hosted_domain: &str) -> Self {
        self.account_info.hosted_domain = if hosted_domain.is_empty() {
            NO_HOSTED_DOMAIN_FOUND.to_owned()
        } else {
            hosted_domain.to_owned()
        };
        self
    }

    /// `AccountInfo::Builder::SetAvatarUrl`. An empty URL is stored as "no
    /// picture URL found".
    pub fn set_avatar_url(mut self, avatar_url: &str) -> Self {
        self.account_info.picture_url = if avatar_url.is_empty() {
            NO_PICTURE_URL_FOUND.to_owned()
        } else {
            avatar_url.to_owned()
        };
        self
    }

    /// `AccountInfo::Builder::SetLastAuthenticationAccessPoint`.
    pub fn set_last_authentication_access_point(mut self, access_point: AccessPoint) -> Self {
        self.account_info.access_point = Some(access_point);
        self
    }

    /// `AccountInfo::Builder::SetIsChildAccount`.
    pub fn set_is_child_account(mut self, is_child_account: Tribool) -> Self {
        self.account_info.is_child_account = is_child_account;
        self
    }

    /// `AccountInfo::Builder::UpdateAccountCapabilitiesWith`.
    pub fn update_account_capabilities_with(mut self, other: &C) -> Self {
        self.account_info.capabilities.update_with(other);
        self
    }

    /// `AccountInfo::Builder::SetAccountCapabilities`.
    pub fn set_account_capabilities(mut self, capabilities: &C) -> Self {
        self.account_info.capabilities = capabilities.clone();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A capabilities value for the tests, with the fields that the C++ tests
    /// set through `AccountCapabilitiesTestMutator`. The C++ `AccountCapabilities`
    /// is not ported. Each field is unknown until it is set.
    #[derive(Clone, Debug, PartialEq)]
    struct FakeCapabilities {
        is_subject_to_enterprise_features: Tribool,
        can_use_edu_features: Tribool,
        can_have_email_address_displayed: Tribool,
        can_show_history_sync_opt_ins_without_minor_mode_restrictions: Tribool,
    }

    impl Default for FakeCapabilities {
        fn default() -> Self {
            Self {
                is_subject_to_enterprise_features: Tribool::Unknown,
                can_use_edu_features: Tribool::Unknown,
                can_have_email_address_displayed: Tribool::Unknown,
                can_show_history_sync_opt_ins_without_minor_mode_restrictions: Tribool::Unknown,
            }
        }
    }

    impl FakeCapabilities {
        /// `AccountCapabilities::AreAnyCapabilitiesKnown`.
        fn are_any_capabilities_known(&self) -> bool {
            [
                self.is_subject_to_enterprise_features,
                self.can_use_edu_features,
                self.can_have_email_address_displayed,
                self.can_show_history_sync_opt_ins_without_minor_mode_restrictions,
            ]
            .iter()
            .any(|value| *value != Tribool::Unknown)
        }
    }

    /// Copies each capability that `other` knows and this one does not. Returns
    /// true when something was copied.
    fn update_capability(field: &mut Tribool, other: Tribool) -> bool {
        if *field == Tribool::Unknown && other != Tribool::Unknown {
            *field = other;
            return true;
        }
        false
    }

    impl AccountCapabilitiesApi for FakeCapabilities {
        fn update_with(&mut self, other: &Self) -> bool {
            let mut modified = false;
            modified |= update_capability(
                &mut self.is_subject_to_enterprise_features,
                other.is_subject_to_enterprise_features,
            );
            modified |=
                update_capability(&mut self.can_use_edu_features, other.can_use_edu_features);
            modified |= update_capability(
                &mut self.can_have_email_address_displayed,
                other.can_have_email_address_displayed,
            );
            modified |= update_capability(
                &mut self.can_show_history_sync_opt_ins_without_minor_mode_restrictions,
                other.can_show_history_sync_opt_ins_without_minor_mode_restrictions,
            );
            modified
        }
        fn is_subject_to_enterprise_features(&self) -> Tribool {
            self.is_subject_to_enterprise_features
        }
        fn can_use_edu_features(&self) -> Tribool {
            self.can_use_edu_features
        }
        fn can_have_email_address_displayed(&self) -> Tribool {
            self.can_have_email_address_displayed
        }
    }

    /// `AccountCapabilitiesTestMutator`: a capabilities value with the fields
    /// that `set` sets.
    fn capabilities_with(set: impl FnOnce(&mut FakeCapabilities)) -> FakeCapabilities {
        let mut capabilities = FakeCapabilities::default();
        set(&mut capabilities);
        capabilities
    }

    /// `gfx::test::CreateImage(size)`: a `size` by `size` green bitmap, as one
    /// 1x N32 representation.
    fn create_image(size: i32) -> Image {
        let mut bitmap = third_party_api::skia::Bitmap::new(
            third_party_api::skia::ImageInfo::n32_premul(size, size),
        )
        .unwrap_or_default();
        // SK_ColorGREEN, opaque, in N32 byte order: blue, green, red, alpha.
        for pixel in bitmap.pixels_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&[0, 255, 0, 255]);
        }
        Image::create_from_1x_bitmap(bitmap).unwrap_or_default()
    }

    type Info = AccountInfo<FakeCapabilities>;

    fn features_without_gaia_id_enforcement() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, false);
        features
    }

    #[test]
    fn create_with_possibly_empty_gaia_id() {
        let features = features_without_gaia_id_enforcement();
        let info: Info = AccountInfoBuilder::create_with_possibly_empty_gaia_id(
            &GaiaId::default(),
            "test@example.org",
            &features,
        )
        .build(&features);

        assert!(info.get_gaia_id().empty());
        assert_eq!(info.get_email(), "test@example.org");
    }

    #[test]
    fn create_with_possibly_empty_gaia_id_and_email() {
        let features = features_without_gaia_id_enforcement();

        let info_empty_gaia: Info =
            AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
                &GaiaId::default(),
                "test@example.org",
                &features,
            )
            .build(&features);
        assert!(info_empty_gaia.get_gaia_id().empty());
        assert_eq!(info_empty_gaia.get_email(), "test@example.org");

        let info_empty_email: Info =
            AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
                &GaiaId::new("test_gaia_id".to_string()),
                "",
                &features,
            )
            .build(&features);
        assert_eq!(
            info_empty_email.get_gaia_id(),
            &GaiaId::new("test_gaia_id".to_string())
        );
        assert!(info_empty_email.get_email().is_empty());

        let info_empty_both: Info =
            AccountInfoBuilder::create_with_possibly_empty_gaia_id_and_email(
                &GaiaId::default(),
                "",
                &features,
            )
            .build(&features);
        assert!(info_empty_both.get_gaia_id().empty());
        assert!(info_empty_both.get_email().is_empty());
    }

    #[test]
    fn hosted_domain_sentinel_is_empty_string() {
        let info: Info = AccountInfoBuilder::new(&GaiaId::new("1".to_string()), "a@b.c")
            .set_hosted_domain("")
            .build(&features_without_gaia_id_enforcement());
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(
            Info::is_managed_domain(NO_HOSTED_DOMAIN_FOUND),
            Tribool::False
        );
    }

    type Builder = AccountInfoBuilder<FakeCapabilities>;

    fn gaia(value: &str) -> GaiaId {
        GaiaId::new(value.to_owned())
    }

    fn account_id(value: &str) -> CoreAccountId {
        CoreAccountId::from_gaia_id(&gaia(value))
    }

    /// The `AccountInfo` of the C++ tests that set up a `CoreAccountInfo` with
    /// the Gaia ID and the email.
    fn test_info() -> Info {
        Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_is_under_advanced_protection(true)
            .build(&FeatureList::default())
    }

    #[test]
    fn is_empty() {
        let features = FeatureList::default();
        assert!(Info::default().is_empty());

        let core_info = CoreAccountInfo {
            gaia: gaia("test_gaia"),
            ..CoreAccountInfo::default()
        };
        let info = Builder::from_core_account_info(&core_info, &features).build(&features);
        assert!(!info.is_empty());
    }

    #[test]
    fn is_empty_without_gaia_id_enforcement() {
        let features = features_without_gaia_id_enforcement();

        let core_info = CoreAccountInfo {
            account_id: account_id("test_id"),
            ..CoreAccountInfo::default()
        };
        let info = Builder::from_core_account_info(&core_info, &features).build(&features);
        assert!(!info.is_empty());

        let core_info = CoreAccountInfo {
            email: "test_email@email.com".to_owned(),
            ..CoreAccountInfo::default()
        };
        let info = Builder::from_core_account_info(&core_info, &features).build(&features);
        assert!(!info.is_empty());
    }

    #[test]
    fn get_core_account_info() {
        let info = test_info();
        let core_info = info.get_core_account_info();
        assert_eq!(core_info.account_id, account_id("test_id"));
        assert_eq!(core_info.gaia, gaia("test_id"));
        assert_eq!(core_info.email, "test@example.com");
        assert!(core_info.is_under_advanced_protection);
    }

    #[test]
    fn stream_output() {
        let info = test_info();
        assert_eq!(
            info.to_string(),
            "account_id: test_id, gaia: test_id, email: test@example.com, adv_prot: true"
        );
    }

    #[test]
    fn default_is_invalid() {
        let empty_info = Info::default();
        assert_eq!(empty_info.is_child_account(), Tribool::Unknown);
        assert!(!empty_info.is_valid());
    }

    /// `IsValid()` is true when all mandatory fields are non-empty.
    #[test]
    fn is_valid() {
        let info = Builder::new(&gaia("test_id"), "test_id")
            .set_account_id(&account_id("test_id"))
            .set_full_name("test_name")
            .set_given_name("test_name")
            .set_hosted_domain("test_domain")
            .set_avatar_url("test_picture_url")
            .build(&FeatureList::default());
        assert!(info.is_valid());
    }

    /// `UpdateWith()` ignores an `AccountInfo` with a different account ID.
    #[test]
    fn update_with_different_account_id() {
        let features = FeatureList::default();
        let mut info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .build(&features);
        let other = Builder::new(&gaia("test_other_id"), "test_other@email.org")
            .set_account_id(&account_id("test_other_id"))
            .build(&features);
        assert!(!info.update_with(&other));
        assert_eq!(info.get_gaia_id(), &gaia("test_id"));
        assert_eq!(info.get_email(), "test@example.com");
    }

    /// `UpdateWith()` does not update the fields that are already set to the
    /// same value.
    #[test]
    fn update_with_no_modification() {
        let features = FeatureList::default();
        let mut info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_is_child_account(Tribool::True)
            .set_is_under_advanced_protection(true)
            .set_locale("en")
            .set_last_authentication_access_point(AccessPoint::Settings)
            .build(&features);
        let other = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_is_under_advanced_protection(false)
            .set_locale("en")
            .build(&features);
        assert_eq!(other.is_child_account(), Tribool::Unknown);
        assert_eq!(other.get_last_authentication_access_point(), None);

        assert!(!info.update_with(&other));
        assert_eq!(info.get_gaia_id(), &gaia("test_id"));
        assert_eq!(info.get_email(), "test@example.com");
        assert_eq!(info.get_locale(), Some("en"));
        assert_eq!(
            info.get_last_authentication_access_point(),
            Some(AccessPoint::Settings)
        );
        assert_eq!(info.is_child_account(), Tribool::True);
        assert!(info.is_under_advanced_protection());
    }

    /// `UpdateWith()` sets the "no hosted domain" and "no picture" values when
    /// the other account has them and this one has no value.
    #[test]
    fn update_with_default_values() {
        let features = FeatureList::default();
        let mut info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .build(&features);
        let other = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_hosted_domain("")
            .set_avatar_url(NO_PICTURE_URL_FOUND)
            .build(&features);
        assert!(info.update_with(&other));
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn builder_populates_core_account_info_fields() {
        let info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_is_under_advanced_protection(true)
            .build(&FeatureList::default());
        assert_eq!(info.get_gaia_id(), &gaia("test_id"));
        assert_eq!(info.get_email(), "test@example.com");
        assert_eq!(info.get_account_id(), &account_id("test_id"));
        assert!(info.is_under_advanced_protection());
    }

    #[test]
    fn builder_sets_account_id_from_gaia_id_with_enforcement() {
        let mut features = FeatureList::default();
        features.set_enabled(&GAIA_ACCOUNT_ID_ENFORCEMENT, true);
        let info = Builder::new(&gaia("test_id"), "test@example.com").build(&features);
        assert_eq!(info.get_gaia_id(), &gaia("test_id"));
        assert_eq!(info.get_email(), "test@example.com");
        assert_eq!(info.get_account_id(), &account_id("test_id"));
    }

    #[test]
    fn deprecated_sentinel_values() {
        let info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_hosted_domain(NO_HOSTED_DOMAIN_FOUND)
            .set_avatar_url(NO_PICTURE_URL_FOUND)
            .build(&FeatureList::default());
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn empty_the_same_as_deprecated_sentinel_values() {
        let info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_hosted_domain("")
            .set_avatar_url("")
            .build(&FeatureList::default());
        assert_eq!(info.get_hosted_domain(), Some(""));
        assert_eq!(info.get_avatar_url(), Some(""));
    }

    #[test]
    fn update_with_successful_update() {
        let features = FeatureList::default();
        let mut info: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .build(&features);

        let other_capabilities = capabilities_with(|capabilities| {
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions =
                Tribool::True;
        });
        let other: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_full_name("test_name")
            .set_given_name("test_name")
            .set_locale("fr")
            .set_is_child_account(Tribool::True)
            .set_last_authentication_access_point(AccessPoint::Settings)
            .update_account_capabilities_with(&other_capabilities)
            .build(&features);

        assert!(info.update_with(&other));
        assert_eq!(info.get_gaia_id(), &gaia("test_id"));
        assert_eq!(info.get_email(), "test@example.com");
        assert_eq!(info.get_full_name(), Some("test_name"));
        assert_eq!(info.get_given_name(), Some("test_name"));
        assert_eq!(info.get_locale(), Some("fr"));
        assert_eq!(
            info.get_last_authentication_access_point(),
            Some(AccessPoint::Settings)
        );
        assert_eq!(info.is_child_account(), Tribool::True);
        assert_eq!(
            info.get_account_capabilities()
                .can_show_history_sync_opt_ins_without_minor_mode_restrictions,
            Tribool::True
        );
    }

    #[test]
    fn update_with_default_values_no_override() {
        let features = FeatureList::default();
        let mut info: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_hosted_domain("test_domain")
            .set_avatar_url("test_url")
            .set_account_capabilities(&capabilities_with(|capabilities| {
                capabilities.is_subject_to_enterprise_features = Tribool::True;
            }))
            .build(&features);

        let other: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_account_id(&account_id("test_id"))
            .set_hosted_domain("")
            .set_avatar_url(NO_PICTURE_URL_FOUND)
            .build(&features);

        assert!(!info.update_with(&other));
        assert_eq!(info.get_hosted_domain(), Some("test_domain"));
        assert_eq!(info.get_avatar_url(), Some("test_url"));
    }

    #[test]
    fn getters_empty_account_info() {
        let info: Info = AccountInfo::default();
        assert_eq!(info.get_full_name(), None);
        assert_eq!(info.get_given_name(), None);
        assert_eq!(info.get_hosted_domain(), None);
        assert_eq!(info.get_avatar_url(), None);
        assert_eq!(info.get_last_downloaded_avatar_url_with_size(), None);
        assert!(info.get_avatar_image().is_none());
        assert_eq!(info.get_last_authentication_access_point(), None);
        assert!(!info.get_account_capabilities().are_any_capabilities_known());
        assert_eq!(info.is_child_account(), Tribool::Unknown);
        assert_eq!(info.get_locale(), None);
    }

    #[test]
    fn getters_populated_account_info() {
        let features = FeatureList::default();
        let capabilities = capabilities_with(|capabilities| {
            capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions =
                Tribool::True;
        });
        let info: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_full_name("full_name")
            .set_given_name("given_name")
            .set_hosted_domain("hosted_domain")
            .set_avatar_url("picture_url")
            .set_last_downloaded_avatar_url_with_size("picture_url_with_size")
            .set_avatar_image(&create_image(24))
            .set_last_authentication_access_point(AccessPoint::Settings)
            .update_account_capabilities_with(&capabilities)
            .set_is_child_account(Tribool::False)
            .set_locale("fr")
            .build(&features);

        assert_eq!(info.get_full_name(), Some("full_name"));
        assert_eq!(info.get_given_name(), Some("given_name"));
        assert_eq!(info.get_hosted_domain(), Some("hosted_domain"));
        assert_eq!(info.get_avatar_url(), Some("picture_url"));
        assert_eq!(
            info.get_last_downloaded_avatar_url_with_size(),
            Some("picture_url_with_size")
        );
        assert!(info.get_avatar_image().is_some());
        assert_eq!(
            info.get_last_authentication_access_point(),
            Some(AccessPoint::Settings)
        );
        assert!(info.get_account_capabilities().are_any_capabilities_known());
        assert_eq!(info.is_child_account(), Tribool::False);
        assert_eq!(info.get_locale(), Some("fr"));
    }

    #[test]
    fn set_avatar_image() {
        let info: Info = Builder::new(&gaia("test_id"), "test@example.com")
            .set_avatar_image(&create_image(24))
            .build(&FeatureList::default());
        let image = info.get_avatar_image();
        assert!(image.is_some());
        assert_eq!(image.as_ref().map(Image::width), Some(24));
        assert_eq!(image.as_ref().map(Image::height), Some(24));
    }
}
