// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/history/history_ui_platform_handlers.h`.
//!
//! The header has no `.cc` in the source tree: its functions are implemented
//! for each platform. They are the trait [`HistoryUiPlatformHandlers`], whose
//! implementations are in other files. The mojom types of the handlers are
//! associated types, since no crate has them.

/// `history::kHistorySyncPromoBodySignedInKey`.
pub const HISTORY_SYNC_PROMO_BODY_SIGNED_IN_KEY: &str = "historySyncPromoBodySignedIn";
/// `history::kHistorySyncPromoBodyWebOnlySignedInKey`.
pub const HISTORY_SYNC_PROMO_BODY_WEB_ONLY_SIGNED_IN_KEY: &str =
    "historySyncPromoBodyWebOnlySignedIn";
/// `history::kTurnOnSignedInSyncHistoryPromoBodySignInSyncOffKey`.
pub const TURN_ON_SIGNED_IN_SYNC_HISTORY_PROMO_BODY_SIGN_IN_SYNC_OFF_KEY: &str =
    "turnOnSignedInSyncHistoryPromoBodySignInSyncOff";
/// `history::kSyncHistoryPromoBodyWebOnlySignedInKey`.
pub const SYNC_HISTORY_PROMO_BODY_WEB_ONLY_SIGNED_IN_KEY: &str =
    "syncHistoryPromoBodyWebOnlySignedIn";
/// `history::kIsHistoryClustersEnabledKey`.
pub const IS_HISTORY_CLUSTERS_ENABLED_KEY: &str = "isHistoryClustersEnabled";
/// `history::kManagedByIconKey`.
pub const MANAGED_BY_ICON_KEY: &str = "managedByIcon";
/// `history::kIsManagedKey`.
pub const IS_MANAGED_KEY: &str = "isManaged";
/// `history::kObserveManagedUIMessage`.
pub const OBSERVE_MANAGED_UI_MESSAGE: &str = "observeManagedUI";

/// The platform functions of `history_ui_platform_handlers.h`.
pub trait HistoryUiPlatformHandlers {
    /// `content::WebUIDataSource`.
    type WebUiDataSource;
    /// `Profile`.
    type Profile: ?Sized;
    /// `content::WebUI`.
    type WebUi: ?Sized;
    /// `PrefChangeRegistrar`.
    type PrefChangeRegistrar;
    /// `mojo::PendingRemote<history::mojom::ForeignSessionPage>`.
    type PendingForeignSessionPage;
    /// `mojo::PendingReceiver<history::mojom::ForeignSessionPageHandler>`.
    type PendingForeignSessionPageReceiver;
    /// `history::mojom::ForeignSessionPageHandler`.
    type ForeignSessionPageHandler;
    /// `mojo::PendingReceiver<user_education::mojom::UserEducationMixedTrustHandler>`.
    type PendingUserEducationMixedTrustReceiver;
    /// `user_education::mojom::UserEducationMixedTrustHandler`.
    type UserEducationMixedTrustHandler;

    /// `PopulatePlatformDataSource()`.
    fn populate_platform_data_source(
        &self,
        source: &mut Self::WebUiDataSource,
        profile: &Self::Profile,
    );

    /// `InitializePlatformHandlers()`.
    fn initialize_platform_handlers(
        &self,
        web_ui: &Self::WebUi,
        source: &mut Self::WebUiDataSource,
    );

    /// `InitializePlatformRegistrars()`.
    fn initialize_platform_registrars(
        &self,
        registrar: &mut Self::PrefChangeRegistrar,
        profile: &Self::Profile,
        update_callback: Box<dyn Fn()>,
    );

    /// `UpdatePlatformDataSource()`.
    fn update_platform_data_source(&self, web_ui: &Self::WebUi);

    /// `CreateForeignSessionPageHandler()`.
    fn create_foreign_session_page_handler(
        &self,
        page: Self::PendingForeignSessionPage,
        receiver: Self::PendingForeignSessionPageReceiver,
        web_ui: &Self::WebUi,
    ) -> Box<Self::ForeignSessionPageHandler>;

    /// `CreateUserEducationMixedTrustHandler()`.
    fn create_user_education_mixed_trust_handler(
        &self,
        receiver: Self::PendingUserEducationMixedTrustReceiver,
        web_ui: &Self::WebUi,
    ) -> Box<Self::UserEducationMixedTrustHandler>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_the_webui_names() {
        assert_eq!(IS_MANAGED_KEY, "isManaged");
        assert_eq!(OBSERVE_MANAGED_UI_MESSAGE, "observeManagedUI");
    }
}
