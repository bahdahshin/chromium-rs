// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_prefs.{h,cc}`.
//!
//! [`SigninPrefs`] is a wrapper around the profile's `PrefService` that reads
//! and writes the per-account prefs through [`SigninPrefsAccessor`]. The
//! Android-only pair `SetDeviceSignalsPermanentConsentReceived` and
//! `GetDeviceSignalsPermanentConsentReceived` is not ported, see the crate
//! documentation.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use components_signin_s1::signin_pref_names;
use components_signin_s4::signin_prefs_keys as keys;
use components_signin_s7::signin_prefs_accessor::SigninPrefsAccessor;
use components_signin_s7::signin_prefs_registry::{PassKey, SigninPrefsRegistry};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// The next unassigned ID for account metrics. It is a profile pref, not a
/// per-account one.
pub const ACCOUNT_METRICS_NEXT_UNASSIGNED_ID: &str = "signin.account_metrics_next_unassigned_id";

/// `SigninPrefs::ChromeSigninUserChoice`, the value of the user choice for the
/// Chrome Signin bubble effect.
///
/// - `NoChoice` is the default value, it is applied when the user made no
///   explicit choice yet (on the bubble or the settings).
/// - The user can make a choice through the Chrome Signin bubble by accepting
///   or declining the bubble, leading to `Signin` and `DoNotSignin`.
/// - Dismissing the bubble multiple times is treated as `DoNotSignin` as long
///   as the user is in `NoChoice` mode.
/// - There is no way to go back to `NoChoice` after a choice has been taken or
///   applied.
///
/// The values are persisted to disk through prefs and logs, they should not be
/// renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeSigninUserChoice {
    NoChoice = 0,
    AlwaysAsk = 1,
    Signin = 2,
    DoNotSignin = 3,
}

impl ChromeSigninUserChoice {
    /// Reads a stored value. Values that are not one of the enumerators read as
    /// `NoChoice`. The C++ casts the integer, which gives a value outside the
    /// enumerators, and the port does not keep such a value.
    fn from_stored(value: i32) -> Self {
        match value {
            1 => Self::AlwaysAsk,
            2 => Self::Signin,
            3 => Self::DoNotSignin,
            _ => Self::NoChoice,
        }
    }
}

/// `SigninPrefs::AccountSwitchingTag`: the Smart Account Switching role of an
/// account, used to slice profile metrics by the tag carried by the profile's
/// current primary account.
///
/// The values are persisted to disk through prefs and logs; they should not be
/// renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountSwitchingTag {
    /// Default value for accounts without a Smart Account Switching role.
    None = 0,
    /// The original primary account left behind in the source profile after
    /// switching to a new profile.
    SwitchedFrom = 1,
    /// The target account the user switched to.
    SwitchedTo = 2,
    /// The original primary account after the user returns to it in the
    /// switched profile.
    SwitchedBack = 3,
}

/// `SigninPrefs::CrossDevicePromoSurface`: the surfaces that keep independent
/// per-account cross-device sign-in promo state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossDevicePromoSurface {
    History,
    BookmarkSave,
    PasswordSave,
    AddressSave,
    PaymentSave,
}

/// `SigninPrefs::CrossDevicePromoState`: the per-account state of one surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrossDevicePromoState {
    pub shown_count: i32,
    pub dismissed_count: i32,
    pub last_dismissed_time: Option<Time>,
}

/// The parents of the cross-device promo prefs of `surface`.
fn cross_device_promo_surface_parents(surface: CrossDevicePromoSurface) -> &'static [&'static str] {
    match surface {
        CrossDevicePromoSurface::History => &keys::CROSS_DEVICE_HISTORY_PROMO_PARENTS,
        CrossDevicePromoSurface::BookmarkSave => &keys::CROSS_DEVICE_BOOKMARK_SAVE_PROMO_PARENTS,
        CrossDevicePromoSurface::PasswordSave => &keys::CROSS_DEVICE_PASSWORD_SAVE_PROMO_PARENTS,
        CrossDevicePromoSurface::AddressSave => &keys::CROSS_DEVICE_ADDRESS_SAVE_PROMO_PARENTS,
        CrossDevicePromoSurface::PaymentSave => &keys::CROSS_DEVICE_PAYMENT_SAVE_PROMO_PARENTS,
    }
}

/// The key of the sign-in pref registry for the "pass key" of this crate. The
/// C++ makes it with `base::PassKey<SigninPrefs>()`. Only
/// `SigninPrefsRegistry::create_pass_key_for_testing` is public in
/// `components-signin-s7`, and it makes the same token.
fn pass_key() -> PassKey {
    SigninPrefsRegistry::create_pass_key_for_testing()
}

/// Wrapper around `PrefService` to access and update the account sign-in prefs.
///
/// The prefs are Chrome-specific prefs tied to the accounts (per account per
/// profile). They do not contain information about the accounts, see also
/// `AccountInfo`. Creating the pref entries is lazy: they are created when a
/// value is written. Reading a non-existing pref returns the default value of
/// that pref.
///
/// Account information is stored in a dictionary keyed by the `GaiaId` of the
/// account. Writing a value creates the account dictionary and the pref value
/// if they do not exist yet.
///
/// Unlike the C++ methods, no method takes `&mut self`: the accessor writes
/// through the shared `PrefService`, so all methods take `&self`.
pub struct SigninPrefs<'a> {
    pref_service: &'a PrefService,
    accessor: SigninPrefsAccessor<'a>,
}

impl<'a> SigninPrefs<'a> {
    /// `SigninPrefs::SigninPrefs`.
    pub fn new(pref_service: &'a PrefService) -> Self {
        Self {
            pref_service,
            accessor: SigninPrefsAccessor::new(pref_service, pass_key()),
        }
    }

    /// `SigninPrefs::RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        SigninPrefsAccessor::register_profile_prefs(registry, pass_key());
        registry.register_integer_pref(
            signin_pref_names::HISTORY_SYNC_SUCCESSIVE_DECLINE_COUNT,
            0,
            0,
        );
        registry.register_int64_pref(
            signin_pref_names::HISTORY_SYNC_LAST_DECLINED_TIMESTAMP,
            0,
            0,
        );
        registry.register_integer_pref(ACCOUNT_METRICS_NEXT_UNASSIGNED_ID, 0, 0);
    }

    /// `SigninPrefs::MigrateObsoleteSigninPrefs`.
    pub fn migrate_obsolete_signin_prefs(&self) {
        self.accessor.migrate_obsolete_account_prefs();
        self.accessor.migrate_obsolete_multiple_accounts_prefs();
    }

    /// `SigninPrefs::HasAccountPrefs`.
    pub fn has_account_prefs(&self, gaia_id: &GaiaId) -> bool {
        self.accessor.has_account_prefs(gaia_id)
    }

    /// `SigninPrefs::RemoveAllAccountPrefsExcept`. Returns the number of
    /// single-account dictionaries that were removed.
    pub fn remove_all_account_prefs_except(&self, gaia_ids_to_keep: &BTreeSet<GaiaId>) -> usize {
        self.accessor
            .remove_all_account_prefs_except(gaia_ids_to_keep)
    }

    /// `SigninPrefs::ObserveSigninPrefsChanges`: `callback` runs on every change
    /// in the single-account dictionary and the multi-account metadata list.
    pub fn observe_signin_prefs_changes(registrar: &PrefChangeRegistrar, callback: Rc<dyn Fn()>) {
        SigninPrefsAccessor::observe_changes(registrar, callback, pass_key());
    }

    /// `SigninPrefs::SetChromeSigninInterceptionUserChoice`. An empty `gaia_id`
    /// is a no-op, and so is a value that is already stored.
    pub fn set_chrome_signin_interception_user_choice(
        &self,
        gaia_id: &GaiaId,
        user_choice: ChromeSigninUserChoice,
    ) {
        if gaia_id.empty()
            || self.get_chrome_signin_interception_user_choice(gaia_id) == user_choice
        {
            return;
        }
        self.accessor.set_int_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE,
            user_choice as i32,
            &[],
        );
    }

    /// `SigninPrefs::GetChromeSigninInterceptionUserChoice`. An empty `gaia_id`
    /// reads as `NoChoice`.
    pub fn get_chrome_signin_interception_user_choice(
        &self,
        gaia_id: &GaiaId,
    ) -> ChromeSigninUserChoice {
        if gaia_id.empty() {
            return ChromeSigninUserChoice::NoChoice;
        }
        // No value defaults to 0, which is `NoChoice`.
        ChromeSigninUserChoice::from_stored(self.accessor.get_int_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_USER_CHOICE,
            &[],
        ))
    }

    /// `SigninPrefs::SetAccountMetricsId`: sets the stable account ID.
    pub fn set_account_metrics_id(&self, gaia_id: &GaiaId, id: i32) {
        self.accessor
            .set_int_pref(gaia_id, keys::ACCOUNT_METRICS_ID, id, &[]);
    }

    /// `SigninPrefs::GetAccountMetricsId`: the stable account ID, or `None` if
    /// it is not set.
    pub fn get_account_metrics_id(&self, gaia_id: &GaiaId) -> Option<i32> {
        self.accessor
            .maybe_get_int_pref(gaia_id, keys::ACCOUNT_METRICS_ID, &[])
    }

    /// `SigninPrefs::SetAccountMetricsIdCapped`: the account is capped for
    /// metrics ID allocation, so no ID is allocated for it.
    pub fn set_account_metrics_id_capped(&self, gaia_id: &GaiaId) {
        self.accessor
            .set_boolean_pref(gaia_id, keys::ACCOUNT_METRICS_ID_IS_CAPPED, true, &[]);
    }

    /// `SigninPrefs::IsAccountMetricsIdCapped`.
    pub fn is_account_metrics_id_capped(&self, gaia_id: &GaiaId) -> bool {
        self.accessor
            .get_boolean_pref(gaia_id, keys::ACCOUNT_METRICS_ID_IS_CAPPED, &[])
    }

    /// `SigninPrefs::GetNextAccountMetricsUnassignedId`.
    pub fn get_next_account_metrics_unassigned_id(&self) -> i32 {
        self.pref_service
            .get_integer(ACCOUNT_METRICS_NEXT_UNASSIGNED_ID)
    }

    /// `SigninPrefs::SetNextAccountMetricsUnassignedId`.
    pub fn set_next_account_metrics_unassigned_id(&self, id: i32) {
        self.pref_service
            .set_integer(ACCOUNT_METRICS_NEXT_UNASSIGNED_ID, id);
    }

    /// `SigninPrefs::SetChromeLastSigninTime`.
    pub fn set_chrome_last_signin_time(&self, gaia_id: &GaiaId, last_signin_time: Time) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::CHROME_LAST_SIGNIN_TIME,
            last_signin_time,
            &[],
        );
    }

    /// `SigninPrefs::ClearAllChromeLastSigninTime`.
    pub fn clear_all_chrome_last_signin_time(&self) {
        self.accessor
            .clear_pref_for_all_accounts(keys::CHROME_LAST_SIGNIN_TIME, &[]);
    }

    /// `SigninPrefs::GetChromeLastSigninTime`.
    pub fn get_chrome_last_signin_time(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accessor
            .get_time_pref(gaia_id, keys::CHROME_LAST_SIGNIN_TIME, &[])
    }

    /// `SigninPrefs::SetChromeLastSignoutTime`.
    pub fn set_chrome_last_signout_time(&self, gaia_id: &GaiaId, last_signout_time: Time) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::CHROME_LAST_SIGNOUT_TIME,
            last_signout_time,
            &[],
        );
    }

    /// `SigninPrefs::GetChromeLastSignoutTime`.
    pub fn get_chrome_last_signout_time(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accessor
            .get_time_pref(gaia_id, keys::CHROME_LAST_SIGNOUT_TIME, &[])
    }

    /// `SigninPrefs::SetChromeSigninInterceptionLastBubbleDeclineTime`.
    pub fn set_chrome_signin_interception_last_bubble_decline_time(
        &self,
        gaia_id: &GaiaId,
        last_decline_time: Time,
    ) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_LAST_BUBBLE_DECLINE_TIME,
            last_decline_time,
            &[],
        );
    }

    /// `SigninPrefs::ClearChromeSigninInterceptionLastBubbleDeclineTime`.
    pub fn clear_chrome_signin_interception_last_bubble_decline_time(&self, gaia_id: &GaiaId) {
        self.accessor.clear_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_LAST_BUBBLE_DECLINE_TIME,
            &[],
        );
    }

    /// `SigninPrefs::GetChromeSigninInterceptionLastBubbleDeclineTime`.
    pub fn get_chrome_signin_interception_last_bubble_decline_time(
        &self,
        gaia_id: &GaiaId,
    ) -> Option<Time> {
        self.accessor.get_time_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_LAST_BUBBLE_DECLINE_TIME,
            &[],
        )
    }

    /// `SigninPrefs::IncrementChromeSigninBubbleRepromptCount`. Returns the new
    /// count.
    pub fn increment_chrome_signin_bubble_reprompt_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::GetChromeSigninBubbleRepromptCount`.
    pub fn get_chrome_signin_bubble_reprompt_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::ClearChromeSigninBubbleRepromptCount`.
    pub fn clear_chrome_signin_bubble_reprompt_count(&self, gaia_id: &GaiaId) {
        self.accessor.clear_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::IncrementChromeSigninInterceptionDismissCount`. Returns the
    /// new count.
    pub fn increment_chrome_signin_interception_dismiss_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::GetChromeSigninInterceptionDismissCount`.
    pub fn get_chrome_signin_interception_dismiss_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT, &[])
    }

    /// `SigninPrefs::IncrementPasswordSigninPromoImpressionCount`.
    pub fn increment_password_signin_promo_impression_count(&self, gaia_id: &GaiaId) {
        self.accessor
            .increment_int_pref(gaia_id, keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT, &[]);
    }

    /// `SigninPrefs::GetPasswordSigninPromoImpressionCount`.
    pub fn get_password_signin_promo_impression_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT, &[])
    }

    /// `SigninPrefs::IncrementAddressSigninPromoImpressionCount`.
    pub fn increment_address_signin_promo_impression_count(&self, gaia_id: &GaiaId) {
        self.accessor
            .increment_int_pref(gaia_id, keys::ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT, &[]);
    }

    /// `SigninPrefs::GetAddressSigninPromoImpressionCount`.
    pub fn get_address_signin_promo_impression_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT, &[])
    }

    /// `SigninPrefs::IncrementBookmarkSigninPromoImpressionCount`.
    pub fn increment_bookmark_signin_promo_impression_count(&self, gaia_id: &GaiaId) {
        self.accessor
            .increment_int_pref(gaia_id, keys::BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT, &[]);
    }

    /// `SigninPrefs::GetBookmarkSigninPromoImpressionCount`.
    pub fn get_bookmark_signin_promo_impression_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT, &[])
    }

    /// `SigninPrefs::IncrementBookmarkManagerSigninPromoImpressionCount`.
    pub fn increment_bookmark_manager_signin_promo_impression_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_SHOWN_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::GetBookmarkManagerSigninPromoImpressionCount`.
    pub fn get_bookmark_manager_signin_promo_impression_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_SHOWN_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::IncrementBookmarkManagerSigninPromoDismissCount`.
    pub fn increment_bookmark_manager_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_DISMISS_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::GetBookmarkManagerSigninPromoDismissCount`.
    pub fn get_bookmark_manager_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::BOOKMARK_MANAGER_SIGN_IN_PROMO_DISMISS_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::IncrementSearchAIModeSigninPromoImpressionCount`.
    pub fn increment_search_ai_mode_signin_promo_impression_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::SEARCH_AI_MODE_SIGN_IN_PROMO_SHOWN_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::GetSearchAIModeSigninPromoImpressionCount`.
    pub fn get_search_ai_mode_signin_promo_impression_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::SEARCH_AI_MODE_SIGN_IN_PROMO_SHOWN_COUNT, &[])
    }

    /// `SigninPrefs::IncrementAutofillSigninPromoDismissCount`.
    pub fn increment_autofill_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) {
        self.accessor
            .increment_int_pref(gaia_id, keys::AUTOFILL_SIGN_IN_PROMO_DISMISS_COUNT, &[]);
    }

    /// `SigninPrefs::GetAutofillSigninPromoDismissCount`.
    pub fn get_autofill_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::AUTOFILL_SIGN_IN_PROMO_DISMISS_COUNT, &[])
    }

    /// `SigninPrefs::IncrementSearchAIModeSigninPromoDismissCount`.
    pub fn increment_search_ai_mode_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::SEARCH_AI_MODE_SIGN_IN_PROMO_DISMISS_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::GetSearchAIModeSigninPromoDismissCount`.
    pub fn get_search_ai_mode_signin_promo_dismiss_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::SEARCH_AI_MODE_SIGN_IN_PROMO_DISMISS_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::SetExtensionsExplicitBrowserSignin`.
    pub fn set_extensions_explicit_browser_signin(&self, gaia_id: &GaiaId, enabled: bool) {
        self.accessor.set_boolean_pref(
            gaia_id,
            keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
            enabled,
            &[],
        );
    }

    /// `SigninPrefs::GetExtensionsExplicitBrowserSignin`.
    pub fn get_extensions_explicit_browser_signin(&self, gaia_id: &GaiaId) -> bool {
        self.accessor.get_boolean_pref(
            gaia_id,
            keys::EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
            &[],
        )
    }

    /// `SigninPrefs::SetBookmarksExplicitBrowserSignin`.
    pub fn set_bookmarks_explicit_browser_signin(&self, gaia_id: &GaiaId, enabled: bool) {
        self.accessor.set_boolean_pref(
            gaia_id,
            keys::BOOKMARKS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
            enabled,
            &[],
        );
    }

    /// `SigninPrefs::GetBookmarksExplicitBrowserSignin`.
    pub fn get_bookmarks_explicit_browser_signin(&self, gaia_id: &GaiaId) -> bool {
        self.accessor.get_boolean_pref(
            gaia_id,
            keys::BOOKMARKS_EXPLICIT_BROWSER_SIGNIN_ENABLED,
            &[],
        )
    }

    /// `SigninPrefs::SetPolicyDisclaimerLastRegistrationFailureTime`.
    pub fn set_policy_disclaimer_last_registration_failure_time(
        &self,
        gaia_id: &GaiaId,
        last_registration_failure_time: Time,
    ) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::POLICY_DISCLAIMER_LAST_REGISTRATION_FAILURE_TIME,
            last_registration_failure_time,
            &[],
        );
    }

    /// `SigninPrefs::ClearPolicyDisclaimerLastRegistrationFailureTime`.
    pub fn clear_policy_disclaimer_last_registration_failure_time(&self, gaia_id: &GaiaId) {
        self.accessor.clear_pref(
            gaia_id,
            keys::POLICY_DISCLAIMER_LAST_REGISTRATION_FAILURE_TIME,
            &[],
        );
    }

    /// `SigninPrefs::GetPolicyDisclaimerLastRegistrationFailureTime`.
    pub fn get_policy_disclaimer_last_registration_failure_time(
        &self,
        gaia_id: &GaiaId,
    ) -> Option<Time> {
        self.accessor.get_time_pref(
            gaia_id,
            keys::POLICY_DISCLAIMER_LAST_REGISTRATION_FAILURE_TIME,
            &[],
        )
    }

    /// `SigninPrefs::SetSearchAIModeSigninPromoLastImpressionTime`.
    pub fn set_search_ai_mode_signin_promo_last_impression_time(
        &self,
        gaia_id: &GaiaId,
        last_impression_time: Time,
    ) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::SEARCH_AI_MODE_SIGN_IN_PROMO_LAST_IMPRESSION_TIME,
            last_impression_time,
            &[],
        );
    }

    /// `SigninPrefs::GetSearchAIModeSigninPromoLastImpressionTime`.
    pub fn get_search_ai_mode_signin_promo_last_impression_time(
        &self,
        gaia_id: &GaiaId,
    ) -> Option<Time> {
        self.accessor.get_time_pref(
            gaia_id,
            keys::SEARCH_AI_MODE_SIGN_IN_PROMO_LAST_IMPRESSION_TIME,
            &[],
        )
    }

    /// `SigninPrefs::GetHistoryPageHistorySyncPromoShownCount`.
    pub fn get_history_page_history_sync_promo_shown_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::IncrementHistoryPageHistorySyncPromoShownCount`.
    pub fn increment_history_page_history_sync_promo_shown_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &[],
        );
    }

    /// `SigninPrefs::GetHistoryPageHistorySyncPromoLastDismissedTimestamp`.
    pub fn get_history_page_history_sync_promo_last_dismissed_timestamp(
        &self,
        gaia_id: &GaiaId,
    ) -> Option<Time> {
        self.accessor.get_time_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_LAST_DISMISSED_TIMESTAMP,
            &[],
        )
    }

    /// `SigninPrefs::SetHistoryPageHistorySyncPromoLastDismissedTimestamp`.
    pub fn set_history_page_history_sync_promo_last_dismissed_timestamp(
        &self,
        gaia_id: &GaiaId,
        last_dismissed_timestamp: Time,
    ) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_LAST_DISMISSED_TIMESTAMP,
            last_dismissed_timestamp,
            &[],
        );
    }

    /// `SigninPrefs::GetHistoryPageHistorySyncPromoShownAfterDismissal`.
    pub fn get_history_page_history_sync_promo_shown_after_dismissal(
        &self,
        gaia_id: &GaiaId,
    ) -> bool {
        self.accessor.get_boolean_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_AFTER_DISMISSAL,
            &[],
        )
    }

    /// `SigninPrefs::SetHistoryPageHistorySyncPromoShownAfterDismissal`.
    pub fn set_history_page_history_sync_promo_shown_after_dismissal(&self, gaia_id: &GaiaId) {
        self.accessor.set_boolean_pref(
            gaia_id,
            keys::HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_AFTER_DISMISSAL,
            true,
            &[],
        );
    }

    /// `SigninPrefs::IncrementBookmarkBatchUploadPromoDismissCountWithLastTime`.
    /// The last dismiss time is the current time.
    pub fn increment_bookmark_batch_upload_promo_dismiss_count_with_last_time(
        &self,
        gaia_id: &GaiaId,
    ) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::BOOKMARK_BATCH_UPLOAD_PROMO_DISMISS_COUNT,
            &[],
        );
        self.accessor.set_time_pref(
            gaia_id,
            keys::BOOKMARK_BATCH_UPLOAD_PROMO_LAST_DISMISS_TIME,
            base_time_now(),
            &[],
        );
    }

    /// `SigninPrefs::GetBookmarkBatchUploadPromoDismissCountWithLastTime`:
    /// returns the number of times the promo was dismissed and the last time it
    /// was dismissed.
    pub fn get_bookmark_batch_upload_promo_dismiss_count_with_last_time(
        &self,
        gaia_id: &GaiaId,
    ) -> (i32, Option<Time>) {
        (
            self.accessor.get_int_pref(
                gaia_id,
                keys::BOOKMARK_BATCH_UPLOAD_PROMO_DISMISS_COUNT,
                &[],
            ),
            self.accessor.get_time_pref(
                gaia_id,
                keys::BOOKMARK_BATCH_UPLOAD_PROMO_LAST_DISMISS_TIME,
                &[],
            ),
        )
    }

    /// `SigninPrefs::SetBatchUploadLastUploadRemainingLocalDataCount`.
    pub fn set_batch_upload_last_upload_remaining_local_data_count(
        &self,
        gaia_id: &GaiaId,
        count: i32,
    ) {
        self.accessor.set_int_pref(
            gaia_id,
            keys::BATCH_UPLOAD_LAST_UPLOAD_REMAINING_LOCAL_DATA_COUNT,
            count,
            &[],
        );
    }

    /// `SigninPrefs::GetBatchUploadLastUploadRemainingLocalDataCount`.
    pub fn get_batch_upload_last_upload_remaining_local_data_count(
        &self,
        gaia_id: &GaiaId,
    ) -> Option<i32> {
        self.accessor.maybe_get_int_pref(
            gaia_id,
            keys::BATCH_UPLOAD_LAST_UPLOAD_REMAINING_LOCAL_DATA_COUNT,
            &[],
        )
    }

    /// `SigninPrefs::SetAccountSwitchingTag`.
    ///
    /// # Panics
    ///
    /// Panics if `tag` is `AccountSwitchingTag::None` or `switch_time` is null,
    /// as the C++ `CHECK`s do.
    pub fn set_account_switching_tag(
        &self,
        gaia_id: &GaiaId,
        tag: AccountSwitchingTag,
        switch_time: Time,
    ) {
        assert_ne!(
            tag,
            AccountSwitchingTag::None,
            "an account switching tag must not be None"
        );
        assert!(!switch_time.is_null(), "the switch time must not be null");
        self.accessor
            .set_int_pref(gaia_id, keys::ACCOUNT_SWITCHING_TAG, tag as i32, &[]);
        self.accessor
            .set_time_pref(gaia_id, keys::ACCOUNT_SWITCHING_TIME, switch_time, &[]);
    }

    /// `SigninPrefs::GetAccountSwitchingTag`. Returns `None` if the tag is unset
    /// or invalid.
    pub fn get_account_switching_tag(&self, gaia_id: &GaiaId) -> AccountSwitchingTag {
        let value = self
            .accessor
            .get_int_pref(gaia_id, keys::ACCOUNT_SWITCHING_TAG, &[]);
        // 0 is `None`. A value that is not one of the tags (`kMaxValue` is
        // `SwitchedBack`) also reads as `None`.
        match value {
            1 => AccountSwitchingTag::SwitchedFrom,
            2 => AccountSwitchingTag::SwitchedTo,
            3 => AccountSwitchingTag::SwitchedBack,
            _ => AccountSwitchingTag::None,
        }
    }

    /// `SigninPrefs::GetAccountSwitchingTime`.
    pub fn get_account_switching_time(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accessor
            .get_time_pref(gaia_id, keys::ACCOUNT_SWITCHING_TIME, &[])
    }

    /// `SigninPrefs::SetAccountSwitchingSourceAccountHash`.
    ///
    /// # Panics
    ///
    /// Panics if `source_account_hash` is not valid, as the C++ `CHECK` does.
    pub fn set_account_switching_source_account_hash(
        &self,
        gaia_id: &GaiaId,
        source_account_hash: &GaiaIdHash,
    ) {
        assert!(
            source_account_hash.is_valid(),
            "the source account hash must be valid"
        );
        self.accessor.set_string_pref(
            gaia_id,
            keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH,
            &source_account_hash.to_base64(),
            &[],
        );
    }

    /// `SigninPrefs::FindAccountSwitchedFrom`: the `GaiaId` of the first tagged
    /// account whose stored source account hash matches
    /// `source_account_hash`, or `None`.
    pub fn find_account_switched_from(&self, source_account_hash: &GaiaIdHash) -> Option<GaiaId> {
        if !source_account_hash.is_valid() {
            return None;
        }
        let target_hash = source_account_hash.to_base64();
        for (key, value) in &self.accessor.get_account_prefs_dict() {
            if key.is_empty() {
                continue;
            }
            let Some(account_dict) = value.as_dict() else {
                continue;
            };
            let stored_hash = account_dict
                .get(keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH)
                .and_then(Value::as_str);
            if stored_hash != Some(target_hash.as_str()) {
                continue;
            }
            let gaia_id = GaiaId::new(key.clone());
            // Ignore a stray hash on an untagged or invalid entry.
            if self.get_account_switching_tag(&gaia_id) == AccountSwitchingTag::None {
                continue;
            }
            return Some(gaia_id);
        }
        None
    }

    /// `SigninPrefs::ClearAllAccountSwitchingTags`: clears the tags, the switch
    /// times and the source account hashes of all accounts.
    pub fn clear_all_account_switching_tags(&self) {
        self.accessor
            .clear_pref_for_all_accounts(keys::ACCOUNT_SWITCHING_TAG, &[]);
        self.accessor
            .clear_pref_for_all_accounts(keys::ACCOUNT_SWITCHING_TIME, &[]);
        self.accessor
            .clear_pref_for_all_accounts(keys::ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH, &[]);
    }

    /// `SigninPrefs::GetGoogleWebActiveDaysBitmask`.
    pub fn get_google_web_active_days_bitmask(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor
            .get_int_pref(gaia_id, keys::GOOGLE_WEB_ACTIVE_DAYS_BITMASK, &[])
    }

    /// `SigninPrefs::GetGoogleWebLastActiveDay`.
    pub fn get_google_web_last_active_day(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accessor
            .get_time_pref(gaia_id, keys::GOOGLE_WEB_LAST_ACTIVE_DAY, &[])
    }

    /// `SigninPrefs::SetGoogleWebActiveDays`.
    ///
    /// # Panics
    ///
    /// Panics if `last_active_day` is null, as the C++ `CHECK` does.
    pub fn set_google_web_active_days(
        &self,
        gaia_id: &GaiaId,
        active_days_bitmask: i32,
        last_active_day: Time,
    ) {
        assert!(
            !last_active_day.is_null(),
            "the last active day must not be null"
        );
        self.accessor.set_int_pref(
            gaia_id,
            keys::GOOGLE_WEB_ACTIVE_DAYS_BITMASK,
            active_days_bitmask,
            &[],
        );
        self.accessor.set_time_pref(
            gaia_id,
            keys::GOOGLE_WEB_LAST_ACTIVE_DAY,
            last_active_day,
            &[],
        );
    }

    /// `SigninPrefs::IncrementAvatarButtonHistorySyncPromoShownCount`.
    pub fn increment_avatar_button_history_sync_promo_shown_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonHistorySyncPromoShownCount`.
    pub fn get_avatar_button_history_sync_promo_shown_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonHistorySyncPromoUsedCount`.
    pub fn increment_avatar_button_history_sync_promo_used_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonHistorySyncPromoUsedCount`.
    pub fn get_avatar_button_history_sync_promo_used_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_HISTORY_SYNC_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadPromoShownCount`.
    pub fn increment_avatar_button_batch_upload_promo_shown_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadPromoShownCount`.
    pub fn get_avatar_button_batch_upload_promo_shown_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadPromoUsedCount`.
    pub fn increment_avatar_button_batch_upload_promo_used_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadPromoUsedCount`.
    pub fn get_avatar_button_batch_upload_promo_used_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadBookmarkPromoShownCount`.
    pub fn increment_avatar_button_batch_upload_bookmark_promo_shown_count(
        &self,
        gaia_id: &GaiaId,
    ) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadBookmarkPromoShownCount`.
    pub fn get_avatar_button_batch_upload_bookmark_promo_shown_count(
        &self,
        gaia_id: &GaiaId,
    ) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadBookmarkPromoUsedCount`.
    pub fn increment_avatar_button_batch_upload_bookmark_promo_used_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadBookmarkPromoUsedCount`.
    pub fn get_avatar_button_batch_upload_bookmark_promo_used_count(
        &self,
        gaia_id: &GaiaId,
    ) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadWindows10DepreciationPromoShownCount`.
    pub fn increment_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(
        &self,
        gaia_id: &GaiaId,
    ) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadWindows10DepreciationPromoShownCount`.
    pub fn get_avatar_button_batch_upload_windows10_depreciation_promo_shown_count(
        &self,
        gaia_id: &GaiaId,
    ) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonBatchUploadWindows10DepreciationPromoUsedCount`.
    pub fn increment_avatar_button_batch_upload_windows10_depreciation_promo_used_count(
        &self,
        gaia_id: &GaiaId,
    ) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonBatchUploadWindows10DepreciationPromoUsedCount`.
    pub fn get_avatar_button_batch_upload_windows10_depreciation_promo_used_count(
        &self,
        gaia_id: &GaiaId,
    ) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonSigninPromoShownCount`.
    pub fn increment_avatar_button_signin_promo_shown_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonSigninPromoShownCount`.
    pub fn get_avatar_button_signin_promo_shown_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_SHOWN_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::IncrementAvatarButtonSigninPromoUsedCount`.
    pub fn increment_avatar_button_signin_promo_used_count(&self, gaia_id: &GaiaId) {
        self.accessor.increment_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonSigninPromoUsedCount`.
    pub fn get_avatar_button_signin_promo_used_count(&self, gaia_id: &GaiaId) -> i32 {
        self.accessor.get_int_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_USED_COUNT,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::SetAvatarButtonSigninPromoLastShownTime`.
    pub fn set_avatar_button_signin_promo_last_shown_time(
        &self,
        gaia_id: &GaiaId,
        last_shown_time: Time,
    ) {
        self.accessor.set_time_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_LAST_SHOWN_TIME,
            last_shown_time,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        );
    }

    /// `SigninPrefs::GetAvatarButtonSigninPromoLastShownTime`.
    pub fn get_avatar_button_signin_promo_last_shown_time(&self, gaia_id: &GaiaId) -> Option<Time> {
        self.accessor.get_time_pref(
            gaia_id,
            keys::AVATAR_BUTTON_SIGNIN_PROMO_LAST_SHOWN_TIME,
            &keys::AVATAR_BUTTON_PROMO_PARENTS,
        )
    }

    /// `SigninPrefs::GetCrossDevicePromoState`.
    pub fn get_cross_device_promo_state(
        &self,
        gaia_id: &GaiaId,
        surface: CrossDevicePromoSurface,
    ) -> CrossDevicePromoState {
        let parents = cross_device_promo_surface_parents(surface);
        CrossDevicePromoState {
            shown_count: self.accessor.get_int_pref(
                gaia_id,
                keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
                parents,
            ),
            dismissed_count: self.accessor.get_int_pref(
                gaia_id,
                keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
                parents,
            ),
            last_dismissed_time: self.accessor.get_time_pref(
                gaia_id,
                keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
                parents,
            ),
        }
    }

    /// `SigninPrefs::SetCrossDevicePromoState`. A `None` last dismissed time
    /// clears that pref.
    pub fn set_cross_device_promo_state(
        &self,
        gaia_id: &GaiaId,
        surface: CrossDevicePromoSurface,
        state: &CrossDevicePromoState,
    ) {
        let parents = cross_device_promo_surface_parents(surface);
        self.accessor.set_int_pref(
            gaia_id,
            keys::CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY,
            state.shown_count,
            parents,
        );
        self.accessor.set_int_pref(
            gaia_id,
            keys::CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY,
            state.dismissed_count,
            parents,
        );
        match state.last_dismissed_time {
            Some(last_dismissed_time) => self.accessor.set_time_pref(
                gaia_id,
                keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
                last_dismissed_time,
                parents,
            ),
            None => {
                self.accessor.clear_pref(
                    gaia_id,
                    keys::CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY,
                    parents,
                );
            }
        }
    }

    /// `SigninPrefs::IncrementAccountSwitchingPromoExplicitDismissalCount`.
    /// Returns the new count.
    pub fn increment_account_switching_promo_explicit_dismissal_count(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> i32 {
        self.accessor.increment_multiple_accounts_int_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        )
    }

    /// `SigninPrefs::GetAccountSwitchingPromoExplicitDismissalCount`.
    pub fn get_account_switching_promo_explicit_dismissal_count(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> i32 {
        self.accessor.get_multiple_accounts_int_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT,
        )
    }

    /// `SigninPrefs::SetAccountSwitchingPromoSuppressedBySwitch`.
    pub fn set_account_switching_promo_suppressed_by_switch(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) {
        self.accessor.set_multiple_accounts_boolean_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
            true,
        );
    }

    /// `SigninPrefs::IsAccountSwitchingPromoSuppressedBySwitch`.
    pub fn is_account_switching_promo_suppressed_by_switch(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> bool {
        self.accessor.get_multiple_accounts_boolean_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH,
        )
    }

    /// `SigninPrefs::SetAccountSwitchingSwitchBackWindowStartTime`.
    pub fn set_account_switching_switch_back_window_start_time(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
        start_time: Time,
    ) {
        self.accessor.set_multiple_accounts_time_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
            start_time,
        );
    }

    /// `SigninPrefs::GetAccountSwitchingSwitchBackWindowStartTime`.
    pub fn get_account_switching_switch_back_window_start_time(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> Option<Time> {
        self.accessor.get_multiple_accounts_time_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
        )
    }

    /// `SigninPrefs::IncrementAccountSwitchingSwitchBackCount`. Returns the new
    /// count.
    pub fn increment_account_switching_switch_back_count(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> i32 {
        self.accessor.increment_multiple_accounts_int_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_COUNT,
        )
    }

    /// `SigninPrefs::GetAccountSwitchingSwitchBackCount`.
    pub fn get_account_switching_switch_back_count(
        &self,
        gaia_id_1: &GaiaId,
        gaia_id_2: &GaiaId,
    ) -> i32 {
        self.accessor.get_multiple_accounts_int_pref(
            &pair(gaia_id_1, gaia_id_2),
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_COUNT,
        )
    }

    /// `SigninPrefs::ClearAllAccountSwitchingSwitchBackWindows`: clears the
    /// window start time and the switch-back count across all pairs.
    pub fn clear_all_account_switching_switch_back_windows(&self) {
        self.accessor.clear_multiple_accounts_pref_for_all_entries(
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME,
        );
        self.accessor.clear_multiple_accounts_pref_for_all_entries(
            keys::ACCOUNT_SWITCHING_SWITCH_BACK_COUNT,
        );
    }

    /// `SigninPrefs::SetDeprecatedPrefForTesting`.
    pub fn set_deprecated_pref_for_testing(&self, gaia_id: &GaiaId) {
        self.accessor.set_deprecated_pref_for_testing(gaia_id);
    }

    /// `SigninPrefs::GetDeprecatedPrefForTesting`.
    pub fn get_deprecated_pref_for_testing(&self, gaia_id: &GaiaId) -> Option<i32> {
        self.accessor.get_deprecated_pref_for_testing(gaia_id)
    }
}

/// `base::Time::Now()`: the system clock. The sign-in prefs read the time only
/// in `IncrementBookmarkBatchUploadPromoDismissCountWithLastTime`.
pub(crate) fn base_time_now() -> Time {
    use std::time::{SystemTime, UNIX_EPOCH};
    let delta = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since_epoch) => {
            TimeDelta::from_micros(i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX))
        }
        Err(before_epoch) => {
            let micros = i64::try_from(before_epoch.duration().as_micros()).unwrap_or(i64::MAX);
            -TimeDelta::from_micros(micros)
        }
    };
    Time::UNIX_EPOCH + delta
}

/// The unordered pair `{gaia_id_1, gaia_id_2}` of the multi-account prefs, as
/// the `base::flat_set` that the accessor takes.
fn pair(gaia_id_1: &GaiaId, gaia_id_2: &GaiaId) -> BTreeSet<GaiaId> {
    BTreeSet::from([gaia_id_1.clone(), gaia_id_2.clone()])
}

#[cfg(test)]
mod tests;
