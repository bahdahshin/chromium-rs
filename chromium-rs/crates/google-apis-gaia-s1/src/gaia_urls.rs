// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/gaia_urls.h` and `google_apis/gaia/gaia_urls.cc`: the URLs
//! of the Google authentication service, and of the OAuth2 and API servers.
//!
//! The C++ class is a process singleton that reads the command line and the
//! Gaia config file. Here the caller supplies them through
//! [`GaiaUrlEnvironment`]. The environment also parses and resolves URLs, which
//! needs the URL parser that is not in a crate yet.

use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// Command-line switch that overrides the Google URL. `switches::kGoogleUrl`.
const GOOGLE_URL_SWITCH: &str = "google-url";
/// Command-line switch that overrides the Gaia origin. `switches::kGaiaUrl`.
const GAIA_URL_SWITCH: &str = "gaia-url";
/// Command-line switch that overrides the Google APIs base URL.
/// `switches::kGoogleApisUrl`.
const GOOGLE_APIS_URL_SWITCH: &str = "google-apis-url";
/// Command-line switch that overrides the LSO origin. `switches::kLsoUrl`.
const LSO_URL_SWITCH: &str = "lso-url";
/// Command-line switch that overrides the OAuth account manager origin.
/// `switches::kOAuthAccountManagerUrl`.
const OAUTH_ACCOUNT_MANAGER_URL_SWITCH: &str = "oauth-account-manager-url";

const DEFAULT_GOOGLE_URL: &str = "http://google.com";
const DEFAULT_GAIA_URL: &str = "https://accounts.google.com";
const DEFAULT_GOOGLE_APIS_BASE_URL: &str = "https://www.googleapis.com";
const DEFAULT_OAUTH2_MTLS_BASE_URL: &str = "https://oauth2.mtls.googleapis.com";
const DEFAULT_OAUTH_ACCOUNT_MANAGER_BASE_URL: &str = "https://oauthaccountmanager.googleapis.com";
const DEFAULT_OAUTH_ACCOUNT_MANAGER_MTLS_BASE_URL: &str =
    "https://oauthaccountmanager.mtls.googleapis.com";
const DEFAULT_ACCOUNT_CAPABILITIES_BASE_URL: &str = "https://accountcapabilities-pa.googleapis.com";
const DEFAULT_CLASSROOM_API_BASE_URL: &str = "https://classroom.googleapis.com";
const DEFAULT_TASKS_API_BASE_URL: &str = "https://tasks.googleapis.com";
const DEFAULT_PEOPLE_API_BASE_URL: &str = "https://people.googleapis.com";
const DEFAULT_KIDS_MANAGEMENT_API_BASE_URL: &str = "https://kidsmanagement-pa.googleapis.com";

const EMBEDDED_SETUP_CHROMEOS_URL_SUFFIX: &str = "embedded/setup/v2/chromeos";
const EMBEDDED_REAUTH_CHROMEOS_URL_SUFFIX: &str = "embedded/reauth/chromeos";
const EMBEDDED_SETUP_CHROMEOS_KID_SIGNUP_URL_SUFFIX: &str = "embedded/setup/kidsignup/chromeos";
const EMBEDDED_SETUP_CHROMEOS_KID_SIGNIN_URL_SUFFIX: &str = "embedded/setup/kidsignin/chromeos";
const EMBEDDED_SETUP_WINDOWS_URL_SUFFIX: &str = "embedded/setup/windows";
const SAML_REDIRECT_CHROMEOS_URL_SUFFIX: &str = "samlredirect";
const SIGNIN_CHROME_SYNC_DICE: &str = "signin/chrome/sync?ssp=1";
const ACCOUNT_CHOOSER: &str = "AccountChooser";
/// The sync keys retrieval path of ChromeOS. The desktop build uses
/// `encryption/unlock/desktop`.
const SIGNIN_CHROME_SYNC_KEYS_RETRIEVAL_URL_CHROMEOS: &str = "encryption/unlock/chromeos";
const SIGNIN_CHROME_SYNC_KEYS_RETRIEVAL_URL_DESKTOP: &str = "encryption/unlock/desktop";
const SIGNIN_CHROME_SYNC_KEYS_RECOVERABILITY_URL_SUFFIX: &str = "?kdi=CAIaDgoKY2hyb21lc3luYxAB";
const SIGNIN_CHROME_PASSKEY_UNLOCK_DESKTOP_EMBEDDED_URL: &str = "encryption/unlock/desktopembedded";
const PASSKEY_UNLOCK_URL_KDI_PARAMETER: &str = "CAESDgoMaHdfcHJvdGVjdGVk";
const SERVICE_LOGOUT_URL_SUFFIX: &str = "Logout";
const BLANK_PAGE_SUFFIX: &str = "chrome/blank.html";
const OAUTH_MULTILOGIN_SUFFIX: &str = "oauth/multilogin";
const LIST_ACCOUNTS_SUFFIX: &str = "ListAccounts?json=standard&laf=b64bin";
const EMBEDDED_SIGNIN_SUFFIX: &str = "embedded/setup/chrome/usermenu";
const ADD_ACCOUNT_SUFFIX: &str = "AddSession";
const REAUTH_SUFFIX: &str = "embedded/xreauth/chrome";
const GET_CHECK_CONNECTION_INFO_SUFFIX: &str = "GetCheckConnectionInfo";
const OAUTH2_REVOKE_URL_SUFFIX: &str = "o/oauth2/revoke";
const OAUTH2_TOKEN_URL_SUFFIX: &str = "oauth2/v4/token";
const OAUTH2_TOKEN_INFO_URL_SUFFIX: &str = "oauth2/v2/tokeninfo";
const OAUTH_USER_INFO_URL_SUFFIX: &str = "oauth2/v1/userinfo";
const REAUTH_API_URL_SUFFIX: &str = "reauth/v1beta/users/";
const MTLS_OAUTH2_TOKEN_URL_SUFFIX: &str = "token";
const OAUTH2_ISSUE_TOKEN_URL_SUFFIX: &str = "v1/issuetoken";
const OAUTH2_UPGRADE_TOKEN_URL_SUFFIX: &str = "v1/upgradetoken";
const ACCOUNT_CAPABILITIES_BATCH_GET_URL_SUFFIX: &str = "v1/accountcapabilities:batchGet";
const ROTATE_BOUND_COOKIES_URL_SUFFIX: &str = "RotateBoundCookies";

/// The services that the URLs are read from: the command line, the Gaia config
/// file, the feature flags, the OAuth2 client, the platform and the URL
/// parser. The caller supplies them. The C++ code reads them from globals.
pub trait GaiaUrlEnvironment: UrlFunctions {
    /// The value of a command-line switch, or `None` if the switch is not set.
    /// A switch without a value has `Some("")`.
    fn switch_value(&self, name: &str) -> Option<String>;

    /// The valid URL that the Gaia config file holds under `key`, or `None` if
    /// there is no config file, no such key, or the URL is not valid. The C++
    /// `GaiaConfig::GetURLIfExists()`.
    fn config_url(&self, key: &str) -> Option<GURL>;

    /// `net::AppendQueryParameter()`: `url` with `name=value` added to its
    /// query.
    fn append_query_parameter(&self, url: &GURL, name: &str, value: &str) -> GURL;

    /// Whether `gaia::features::kSigninChromeSyncKeysUrlUsesAccountIndex` is
    /// enabled.
    fn sync_keys_url_uses_account_index(&self) -> bool;

    /// Whether the build is for ChromeOS. Some URLs differ on ChromeOS.
    fn is_chromeos(&self) -> bool;

    /// The OAuth2 client ID of the main Chrome client, `GetOAuth2ClientID(
    /// CLIENT_MAIN)`.
    fn oauth2_chrome_client_id(&self) -> &str;

    /// The OAuth2 client secret of the main Chrome client, `GetOAuth2ClientSecret(
    /// CLIENT_MAIN)`.
    fn oauth2_chrome_client_secret(&self) -> &str;
}

/// Returns the URL of a command-line switch, or `default_value` when the switch
/// is not set. The C++ `GetSwitchValueWithDefault()`.
fn get_switch_value_with_default<E: GaiaUrlEnvironment>(
    env: &E,
    switch_value: &str,
    default_value: &str,
) -> String {
    env.switch_value(switch_value)
        .unwrap_or_else(|| default_value.to_string())
}

/// Parses a URL. The C++ `GURL(std::string)` constructor.
fn parse_url<E: GaiaUrlEnvironment>(env: &E, text: &str) -> GURL {
    GURL::from_bytes(env, text.as_bytes())
}

/// The C++ `GetURLSwitchValueWithDefault()`.
fn get_url_switch_value_with_default<E: GaiaUrlEnvironment>(
    env: &E,
    switch_value: &str,
    default_value: &str,
) -> GURL {
    let string_value = get_switch_value_with_default(env, switch_value, default_value);
    let result = parse_url(env, &string_value);
    if result.is_valid() {
        return result;
    }
    // The C++ code logs an error here.
    parse_url(env, default_value)
}

/// The C++ `GetOriginSwitchValueWithDefault()`.
fn get_origin_switch_value_with_default<E: GaiaUrlEnvironment>(
    env: &E,
    switch_value: &str,
    default_value: &str,
) -> Origin {
    let string_value = get_switch_value_with_default(env, switch_value, default_value);
    let parsed = parse_url(env, &string_value);
    let result = Origin::create(env, &parsed);
    let result_url = result.get_url(env);
    if result_url.scheme_is_http_or_https() && result_url == parsed {
        return result;
    }
    // The C++ code logs an error here.
    Origin::create(env, &parse_url(env, default_value))
}

/// The C++ `SetDefaultURLIfInvalid()`.
fn set_default_url_if_invalid<E: GaiaUrlEnvironment>(
    env: &E,
    url_to_set: &mut GURL,
    switch_value: &str,
    default_value: &str,
) {
    if !url_to_set.is_valid() {
        *url_to_set = get_url_switch_value_with_default(env, switch_value, default_value);
    }
}

/// The C++ `SetDefaultOriginIfOpaqueOrInvalidScheme()`.
fn set_default_origin_if_opaque_or_invalid_scheme<E: GaiaUrlEnvironment>(
    env: &E,
    origin_to_set: &mut Origin,
    switch_value: &str,
    default_value: &str,
) {
    if origin_to_set.opaque() || !origin_to_set.get_url(env).scheme_is_http_or_https() {
        *origin_to_set = get_origin_switch_value_with_default(env, switch_value, default_value);
    }
}

/// The C++ `ResolveURLIfInvalid()`.
fn resolve_url_if_invalid<E: GaiaUrlEnvironment>(
    env: &E,
    url_to_set: &mut GURL,
    base_url: &GURL,
    suffix: &str,
) {
    if !url_to_set.is_valid() {
        *url_to_set = base_url.resolve(env, suffix.as_bytes());
    }
}

/// Sets `slot` to the URL of the config file under `key`, if there is one. The
/// C++ `config->GetURLIfExists(URL_KEY_AND_PTR(name))`.
fn set_from_config<E: GaiaUrlEnvironment>(env: &E, key: &str, slot: &mut GURL) {
    if let Some(url) = env.config_url(key) {
        *slot = url;
    }
}

/// The URLs of the Google authentication service and its related servers.
#[derive(Debug)]
pub struct GaiaUrls {
    google_url: GURL,
    secure_google_url: GURL,
    gaia_origin: Origin,
    lso_origin_url: GURL,
    google_apis_origin_url: GURL,
    oauth2_mtls_origin_url: GURL,
    oauth_account_manager_origin_url: GURL,
    oauth_account_manager_mtls_origin_url: GURL,
    account_capabilities_origin_url: GURL,
    classroom_api_origin_url: GURL,
    tasks_api_origin_url: GURL,
    people_api_origin_url: GURL,
    kids_management_api_origin_url: GURL,
    embedded_setup_chromeos_url: GURL,
    embedded_setup_chromeos_kid_signup_url: GURL,
    embedded_setup_chromeos_kid_signin_url: GURL,
    embedded_setup_windows_url: GURL,
    embedded_reauth_chromeos_url: GURL,
    saml_redirect_chromeos_url: GURL,
    signin_chrome_sync_dice: GURL,
    reauth_chrome_dice: GURL,
    signin_chrome_sync_keys_retrieval_url: GURL,
    signin_chrome_passkey_unlock_url: GURL,
    signin_chrome_sync_keys_recoverability_degraded_url: GURL,
    signin_chrome_passkey_unlock_desktop_embedded_url: GURL,
    service_logout_url: GURL,
    blank_page_url: GURL,
    oauth_multilogin_url: GURL,
    oauth_user_info_url: GURL,
    list_accounts_url: GURL,
    embedded_signin_url: GURL,
    add_account_url: GURL,
    reauth_url: GURL,
    account_capabilities_batch_get_url: GURL,
    get_check_connection_info_url: GURL,
    oauth2_token_url: GURL,
    mtls_oauth2_token_url: GURL,
    oauth2_issue_token_url: GURL,
    mtls_oauth2_issue_token_url: GURL,
    oauth2_upgrade_token_url: GURL,
    oauth2_token_info_url: GURL,
    oauth2_revoke_url: GURL,
    reauth_api_url: GURL,
    rotate_bound_cookies_url: GURL,
}

/// Defines getters that return a reference to a field. The C++ `const GURL&`
/// accessors.
macro_rules! getter {
    ($(#[$doc:meta])* $name:ident, $field:ident, $ty:ty) => {
        $(#[$doc])*
        pub fn $name(&self) -> &$ty {
            &self.$field
        }
    };
}

impl GaiaUrls {
    /// Creates the URLs from the command line, the config file and the
    /// defaults. The C++ constructor, which calls `InitializeFromConfig()` and
    /// then `InitializeDefault()`.
    pub fn new<E: GaiaUrlEnvironment>(env: &E) -> GaiaUrls {
        let mut urls = GaiaUrls::empty();
        urls.initialize_from_config(env);
        urls.initialize_default(env);
        urls
    }

    /// The URLs before they are initialized.
    fn empty() -> GaiaUrls {
        GaiaUrls {
            google_url: GURL::default(),
            secure_google_url: GURL::default(),
            gaia_origin: Origin::default(),
            lso_origin_url: GURL::default(),
            google_apis_origin_url: GURL::default(),
            oauth2_mtls_origin_url: GURL::default(),
            oauth_account_manager_origin_url: GURL::default(),
            oauth_account_manager_mtls_origin_url: GURL::default(),
            account_capabilities_origin_url: GURL::default(),
            classroom_api_origin_url: GURL::default(),
            tasks_api_origin_url: GURL::default(),
            people_api_origin_url: GURL::default(),
            kids_management_api_origin_url: GURL::default(),
            embedded_setup_chromeos_url: GURL::default(),
            embedded_setup_chromeos_kid_signup_url: GURL::default(),
            embedded_setup_chromeos_kid_signin_url: GURL::default(),
            embedded_setup_windows_url: GURL::default(),
            embedded_reauth_chromeos_url: GURL::default(),
            saml_redirect_chromeos_url: GURL::default(),
            signin_chrome_sync_dice: GURL::default(),
            reauth_chrome_dice: GURL::default(),
            signin_chrome_sync_keys_retrieval_url: GURL::default(),
            signin_chrome_passkey_unlock_url: GURL::default(),
            signin_chrome_sync_keys_recoverability_degraded_url: GURL::default(),
            signin_chrome_passkey_unlock_desktop_embedded_url: GURL::default(),
            service_logout_url: GURL::default(),
            blank_page_url: GURL::default(),
            oauth_multilogin_url: GURL::default(),
            oauth_user_info_url: GURL::default(),
            list_accounts_url: GURL::default(),
            embedded_signin_url: GURL::default(),
            add_account_url: GURL::default(),
            reauth_url: GURL::default(),
            account_capabilities_batch_get_url: GURL::default(),
            get_check_connection_info_url: GURL::default(),
            oauth2_token_url: GURL::default(),
            mtls_oauth2_token_url: GURL::default(),
            oauth2_issue_token_url: GURL::default(),
            mtls_oauth2_issue_token_url: GURL::default(),
            oauth2_upgrade_token_url: GURL::default(),
            oauth2_token_info_url: GURL::default(),
            oauth2_revoke_url: GURL::default(),
            reauth_api_url: GURL::default(),
            rotate_bound_cookies_url: GURL::default(),
        }
    }

    /// Reads the URLs of the config file. The C++ `InitializeFromConfig()`.
    /// Without a config file, the origin stays opaque, as it is in C++.
    fn initialize_from_config<E: GaiaUrlEnvironment>(&mut self, env: &E) {
        set_from_config(env, "google_url", &mut self.google_url);
        set_from_config(env, "secure_google_url", &mut self.secure_google_url);
        let gaia_origin_url = env.config_url("gaia_url").unwrap_or_default();
        self.gaia_origin = Origin::create(env, &gaia_origin_url);
        set_from_config(env, "lso_origin_url", &mut self.lso_origin_url);
        set_from_config(
            env,
            "google_apis_origin_url",
            &mut self.google_apis_origin_url,
        );
        set_from_config(
            env,
            "oauth2_mtls_origin_url",
            &mut self.oauth2_mtls_origin_url,
        );
        set_from_config(
            env,
            "oauth_account_manager_origin_url",
            &mut self.oauth_account_manager_origin_url,
        );
        set_from_config(
            env,
            "oauth_account_manager_mtls_origin_url",
            &mut self.oauth_account_manager_mtls_origin_url,
        );
        set_from_config(
            env,
            "account_capabilities_origin_url",
            &mut self.account_capabilities_origin_url,
        );
        set_from_config(
            env,
            "classroom_api_origin_url",
            &mut self.classroom_api_origin_url,
        );
        set_from_config(env, "tasks_api_origin_url", &mut self.tasks_api_origin_url);
        set_from_config(
            env,
            "people_api_origin_url",
            &mut self.people_api_origin_url,
        );
        set_from_config(
            env,
            "kids_management_api_origin_url",
            &mut self.kids_management_api_origin_url,
        );
        set_from_config(
            env,
            "embedded_setup_chromeos_url",
            &mut self.embedded_setup_chromeos_url,
        );
        set_from_config(
            env,
            "embedded_setup_chromeos_kid_signup_url",
            &mut self.embedded_setup_chromeos_kid_signup_url,
        );
        set_from_config(
            env,
            "embedded_setup_chromeos_kid_signin_url",
            &mut self.embedded_setup_chromeos_kid_signin_url,
        );
        set_from_config(
            env,
            "embedded_setup_windows_url",
            &mut self.embedded_setup_windows_url,
        );
        set_from_config(
            env,
            "embedded_reauth_chromeos_url",
            &mut self.embedded_reauth_chromeos_url,
        );
        set_from_config(
            env,
            "saml_redirect_chromeos_url",
            &mut self.saml_redirect_chromeos_url,
        );
        set_from_config(
            env,
            "signin_chrome_sync_dice",
            &mut self.signin_chrome_sync_dice,
        );
        set_from_config(env, "reauth_chrome_dice", &mut self.reauth_chrome_dice);
        set_from_config(
            env,
            "signin_chrome_passkey_unlock_url",
            &mut self.signin_chrome_passkey_unlock_url,
        );
        set_from_config(
            env,
            "signin_chrome_sync_keys_retrieval_url",
            &mut self.signin_chrome_sync_keys_retrieval_url,
        );
        set_from_config(
            env,
            "signin_chrome_sync_keys_recoverability_degraded_url",
            &mut self.signin_chrome_sync_keys_recoverability_degraded_url,
        );
        set_from_config(
            env,
            "signin_chrome_passkey_unlock_desktop_embedded_url",
            &mut self.signin_chrome_passkey_unlock_desktop_embedded_url,
        );
        set_from_config(env, "service_logout_url", &mut self.service_logout_url);
        set_from_config(env, "blank_page_url", &mut self.blank_page_url);
        set_from_config(env, "oauth_multilogin_url", &mut self.oauth_multilogin_url);
        set_from_config(env, "oauth_user_info_url", &mut self.oauth_user_info_url);
        set_from_config(env, "list_accounts_url", &mut self.list_accounts_url);
        set_from_config(env, "embedded_signin_url", &mut self.embedded_signin_url);
        set_from_config(env, "add_account_url", &mut self.add_account_url);
        set_from_config(env, "reauth_url", &mut self.reauth_url);
        set_from_config(
            env,
            "account_capabilities_batch_get_url",
            &mut self.account_capabilities_batch_get_url,
        );
        set_from_config(
            env,
            "get_check_connection_info_url",
            &mut self.get_check_connection_info_url,
        );
        set_from_config(env, "oauth2_token_url", &mut self.oauth2_token_url);
        set_from_config(
            env,
            "mtls_oauth2_token_url",
            &mut self.mtls_oauth2_token_url,
        );
        set_from_config(
            env,
            "oauth2_issue_token_url",
            &mut self.oauth2_issue_token_url,
        );
        set_from_config(
            env,
            "mtls_oauth2_issue_token_url",
            &mut self.mtls_oauth2_issue_token_url,
        );
        set_from_config(
            env,
            "oauth2_upgrade_token_url",
            &mut self.oauth2_upgrade_token_url,
        );
        set_from_config(
            env,
            "oauth2_token_info_url",
            &mut self.oauth2_token_info_url,
        );
        set_from_config(env, "oauth2_revoke_url", &mut self.oauth2_revoke_url);
        set_from_config(env, "reauth_api_url", &mut self.reauth_api_url);
        set_from_config(
            env,
            "rotate_bound_cookies_url",
            &mut self.rotate_bound_cookies_url,
        );
    }

    /// Fills in the URLs that are not set by the config file or the command
    /// line. The C++ `InitializeDefault()`. Its `CHECK`s on the Gaia origin
    /// cannot fail, because the default origin is an HTTP or HTTPS origin.
    fn initialize_default<E: GaiaUrlEnvironment>(&mut self, env: &E) {
        set_default_url_if_invalid(
            env,
            &mut self.google_url,
            GOOGLE_URL_SWITCH,
            DEFAULT_GOOGLE_URL,
        );
        set_default_origin_if_opaque_or_invalid_scheme(
            env,
            &mut self.gaia_origin,
            GAIA_URL_SWITCH,
            DEFAULT_GAIA_URL,
        );
        set_default_url_if_invalid(
            env,
            &mut self.lso_origin_url,
            LSO_URL_SWITCH,
            DEFAULT_GAIA_URL,
        );
        set_default_url_if_invalid(
            env,
            &mut self.google_apis_origin_url,
            GOOGLE_APIS_URL_SWITCH,
            DEFAULT_GOOGLE_APIS_BASE_URL,
        );
        if !self.oauth2_mtls_origin_url.is_valid() {
            self.oauth2_mtls_origin_url = parse_url(env, DEFAULT_OAUTH2_MTLS_BASE_URL);
        }
        set_default_url_if_invalid(
            env,
            &mut self.oauth_account_manager_origin_url,
            OAUTH_ACCOUNT_MANAGER_URL_SWITCH,
            DEFAULT_OAUTH_ACCOUNT_MANAGER_BASE_URL,
        );
        if !self.oauth_account_manager_mtls_origin_url.is_valid() {
            self.oauth_account_manager_mtls_origin_url =
                parse_url(env, DEFAULT_OAUTH_ACCOUNT_MANAGER_MTLS_BASE_URL);
        }
        if !self.account_capabilities_origin_url.is_valid() {
            self.account_capabilities_origin_url =
                parse_url(env, DEFAULT_ACCOUNT_CAPABILITIES_BASE_URL);
        }
        if !self.secure_google_url.is_valid() {
            let mut scheme_replacement = Replacements::default();
            scheme_replacement.set_scheme_str(&b"https"[..]);
            self.secure_google_url = self.google_url.replace_components(env, &scheme_replacement);
        }
        if !self.classroom_api_origin_url.is_valid() {
            self.classroom_api_origin_url = parse_url(env, DEFAULT_CLASSROOM_API_BASE_URL);
        }
        if !self.tasks_api_origin_url.is_valid() {
            self.tasks_api_origin_url = parse_url(env, DEFAULT_TASKS_API_BASE_URL);
        }
        if !self.people_api_origin_url.is_valid() {
            self.people_api_origin_url = parse_url(env, DEFAULT_PEOPLE_API_BASE_URL);
        }
        if !self.kids_management_api_origin_url.is_valid() {
            self.kids_management_api_origin_url =
                parse_url(env, DEFAULT_KIDS_MANAGEMENT_API_BASE_URL);
        }

        let gaia_url = self.gaia_origin.get_url(env);
        let keys_retrieval_suffix = if env.is_chromeos() {
            SIGNIN_CHROME_SYNC_KEYS_RETRIEVAL_URL_CHROMEOS
        } else {
            SIGNIN_CHROME_SYNC_KEYS_RETRIEVAL_URL_DESKTOP
        };
        let kdi_suffix = format!("?kdi={}", PASSKEY_UNLOCK_URL_KDI_PARAMETER);
        let passkey_unlock_suffix = format!("{}{}", keys_retrieval_suffix, kdi_suffix);
        let recoverability_suffix = format!(
            "{}{}",
            keys_retrieval_suffix, SIGNIN_CHROME_SYNC_KEYS_RECOVERABILITY_URL_SUFFIX
        );
        let passkey_desktop_suffix = format!(
            "{}{}",
            SIGNIN_CHROME_PASSKEY_UNLOCK_DESKTOP_EMBEDDED_URL, kdi_suffix
        );

        resolve_url_if_invalid(
            env,
            &mut self.embedded_setup_chromeos_url,
            &gaia_url,
            EMBEDDED_SETUP_CHROMEOS_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.embedded_setup_chromeos_kid_signup_url,
            &gaia_url,
            EMBEDDED_SETUP_CHROMEOS_KID_SIGNUP_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.embedded_setup_chromeos_kid_signin_url,
            &gaia_url,
            EMBEDDED_SETUP_CHROMEOS_KID_SIGNIN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.embedded_setup_windows_url,
            &gaia_url,
            EMBEDDED_SETUP_WINDOWS_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.embedded_reauth_chromeos_url,
            &gaia_url,
            EMBEDDED_REAUTH_CHROMEOS_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.saml_redirect_chromeos_url,
            &gaia_url,
            SAML_REDIRECT_CHROMEOS_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.signin_chrome_sync_dice,
            &gaia_url,
            SIGNIN_CHROME_SYNC_DICE,
        );
        resolve_url_if_invalid(
            env,
            &mut self.reauth_chrome_dice,
            &gaia_url,
            ACCOUNT_CHOOSER,
        );
        resolve_url_if_invalid(
            env,
            &mut self.signin_chrome_sync_keys_retrieval_url,
            &gaia_url,
            keys_retrieval_suffix,
        );
        resolve_url_if_invalid(
            env,
            &mut self.signin_chrome_passkey_unlock_url,
            &gaia_url,
            &passkey_unlock_suffix,
        );
        resolve_url_if_invalid(
            env,
            &mut self.signin_chrome_sync_keys_recoverability_degraded_url,
            &gaia_url,
            &recoverability_suffix,
        );
        resolve_url_if_invalid(
            env,
            &mut self.signin_chrome_passkey_unlock_desktop_embedded_url,
            &gaia_url,
            &passkey_desktop_suffix,
        );
        resolve_url_if_invalid(
            env,
            &mut self.service_logout_url,
            &gaia_url,
            SERVICE_LOGOUT_URL_SUFFIX,
        );
        resolve_url_if_invalid(env, &mut self.blank_page_url, &gaia_url, BLANK_PAGE_SUFFIX);
        resolve_url_if_invalid(
            env,
            &mut self.oauth_multilogin_url,
            &gaia_url,
            OAUTH_MULTILOGIN_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.list_accounts_url,
            &gaia_url,
            LIST_ACCOUNTS_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.embedded_signin_url,
            &gaia_url,
            EMBEDDED_SIGNIN_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.add_account_url,
            &gaia_url,
            ADD_ACCOUNT_SUFFIX,
        );
        resolve_url_if_invalid(env, &mut self.reauth_url, &gaia_url, REAUTH_SUFFIX);
        resolve_url_if_invalid(
            env,
            &mut self.get_check_connection_info_url,
            &gaia_url,
            GET_CHECK_CONNECTION_INFO_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.rotate_bound_cookies_url,
            &gaia_url,
            ROTATE_BOUND_COOKIES_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth2_revoke_url,
            &self.lso_origin_url,
            OAUTH2_REVOKE_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth2_token_url,
            &self.google_apis_origin_url,
            OAUTH2_TOKEN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth2_token_info_url,
            &self.google_apis_origin_url,
            OAUTH2_TOKEN_INFO_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth_user_info_url,
            &self.google_apis_origin_url,
            OAUTH_USER_INFO_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.reauth_api_url,
            &self.google_apis_origin_url,
            REAUTH_API_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth2_issue_token_url,
            &self.oauth_account_manager_origin_url,
            OAUTH2_ISSUE_TOKEN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.oauth2_upgrade_token_url,
            &self.oauth_account_manager_origin_url,
            OAUTH2_UPGRADE_TOKEN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.mtls_oauth2_token_url,
            &self.oauth2_mtls_origin_url,
            MTLS_OAUTH2_TOKEN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.mtls_oauth2_issue_token_url,
            &self.oauth_account_manager_mtls_origin_url,
            OAUTH2_ISSUE_TOKEN_URL_SUFFIX,
        );
        resolve_url_if_invalid(
            env,
            &mut self.account_capabilities_batch_get_url,
            &self.account_capabilities_origin_url,
            ACCOUNT_CAPABILITIES_BATCH_GET_URL_SUFFIX,
        );
    }

    getter!(
        /// The Google URL. The C++ `google_url()`.
        google_url, google_url, GURL
    );
    getter!(
        /// The Google URL with HTTPS. The C++ `secure_google_url()`.
        secure_google_url, secure_google_url, GURL
    );
    getter!(
        /// The origin of Gaia. The C++ `gaia_origin()`.
        gaia_origin, gaia_origin, Origin
    );
    getter!(
        /// The URL of the embedded ChromeOS setup. The C++
        /// `embedded_setup_chromeos_url()`.
        embedded_setup_chromeos_url, embedded_setup_chromeos_url, GURL
    );
    getter!(
        /// The URL of the ChromeOS kid sign-up setup. The C++
        /// `embedded_setup_chromeos_kid_signup_url()`.
        embedded_setup_chromeos_kid_signup_url, embedded_setup_chromeos_kid_signup_url, GURL
    );
    getter!(
        /// The URL of the ChromeOS kid sign-in setup. The C++
        /// `embedded_setup_chromeos_kid_signin_url()`.
        embedded_setup_chromeos_kid_signin_url, embedded_setup_chromeos_kid_signin_url, GURL
    );
    getter!(
        /// The URL of the Windows embedded setup. The C++
        /// `embedded_setup_windows_url()`.
        embedded_setup_windows_url, embedded_setup_windows_url, GURL
    );
    getter!(
        /// The URL of the ChromeOS embedded reauth. The C++
        /// `embedded_reauth_chromeos_url()`.
        embedded_reauth_chromeos_url, embedded_reauth_chromeos_url, GURL
    );
    getter!(
        /// The URL of the ChromeOS SAML redirect. The C++
        /// `saml_redirect_chromeos_url()`.
        saml_redirect_chromeos_url, saml_redirect_chromeos_url, GURL
    );
    getter!(
        /// The URL of the Chrome sync sign-in with DICE. The C++
        /// `signin_chrome_sync_dice()`.
        signin_chrome_sync_dice, signin_chrome_sync_dice, GURL
    );
    getter!(
        /// The URL of the Chrome reauth with DICE. The C++ `reauth_chrome_dice()`.
        reauth_chrome_dice, reauth_chrome_dice, GURL
    );
    getter!(
        /// The URL of the service logout. The C++ `service_logout_url()`.
        service_logout_url, service_logout_url, GURL
    );
    getter!(
        /// The URL of OAuth multilogin. The C++ `oauth_multilogin_url()`.
        oauth_multilogin_url, oauth_multilogin_url, GURL
    );
    getter!(
        /// The URL of OAuth user info. The C++ `oauth_user_info_url()`.
        oauth_user_info_url, oauth_user_info_url, GURL
    );
    getter!(
        /// The URL of the embedded sign-in. The C++ `embedded_signin_url()`.
        embedded_signin_url, embedded_signin_url, GURL
    );
    getter!(
        /// The URL to add an account. The C++ `add_account_url()`.
        add_account_url, add_account_url, GURL
    );
    getter!(
        /// The URL of the reauth. The C++ `reauth_url()`.
        reauth_url, reauth_url, GURL
    );
    getter!(
        /// The URL of the batch account capabilities request. The C++
        /// `account_capabilities_batch_get_url()`.
        account_capabilities_batch_get_url, account_capabilities_batch_get_url, GURL
    );
    getter!(
        /// The URL of the OAuth2 token. The C++ `oauth2_token_url()`.
        oauth2_token_url, oauth2_token_url, GURL
    );
    getter!(
        /// The URL of the mTLS OAuth2 token. The C++ `mtls_oauth2_token_url()`.
        mtls_oauth2_token_url, mtls_oauth2_token_url, GURL
    );
    getter!(
        /// The URL of the OAuth2 token issue. The C++ `oauth2_issue_token_url()`.
        oauth2_issue_token_url, oauth2_issue_token_url, GURL
    );
    getter!(
        /// The URL of the mTLS OAuth2 token issue. The C++
        /// `mtls_oauth2_issue_token_url()`.
        mtls_oauth2_issue_token_url, mtls_oauth2_issue_token_url, GURL
    );
    getter!(
        /// The URL of the OAuth2 token upgrade. The C++
        /// `oauth2_upgrade_token_url()`.
        oauth2_upgrade_token_url, oauth2_upgrade_token_url, GURL
    );
    getter!(
        /// The URL of the OAuth2 token info. The C++ `oauth2_token_info_url()`.
        oauth2_token_info_url, oauth2_token_info_url, GURL
    );
    getter!(
        /// The URL of the OAuth2 revoke. The C++ `oauth2_revoke_url()`.
        oauth2_revoke_url, oauth2_revoke_url, GURL
    );
    getter!(
        /// The URL of the reauth API. The C++ `reauth_api_url()`.
        reauth_api_url, reauth_api_url, GURL
    );
    getter!(
        /// The URL to rotate bound cookies. The C++ `rotate_bound_cookies_url()`.
        rotate_bound_cookies_url, rotate_bound_cookies_url, GURL
    );

    /// The URL of the origin of the Classroom API. The C++
    /// `classroom_api_origin_url()`.
    pub fn classroom_api_origin_url(&self) -> &GURL {
        &self.classroom_api_origin_url
    }

    /// The URL of the origin of the Tasks API. The C++ `tasks_api_origin_url()`.
    pub fn tasks_api_origin_url(&self) -> &GURL {
        &self.tasks_api_origin_url
    }

    /// The URL of the origin of the People API. The C++ `people_api_origin_url()`.
    pub fn people_api_origin_url(&self) -> &GURL {
        &self.people_api_origin_url
    }

    /// The URL of the origin of the kids management API. The C++
    /// `kids_management_api_origin_url()`.
    pub fn kids_management_api_origin_url(&self) -> &GURL {
        &self.kids_management_api_origin_url
    }

    /// The URL of the blank page. The C++ `blank_page_url()`.
    pub fn blank_page_url(&self) -> &GURL {
        &self.blank_page_url
    }

    /// The URL of the Google APIs origin. The C++ `google_apis_origin_url()`.
    pub fn google_apis_origin_url(&self) -> &GURL {
        &self.google_apis_origin_url
    }

    /// The URL of the Gaia origin as a URL. The C++ `gaia_url()`.
    pub fn gaia_url<E: GaiaUrlEnvironment>(&self, env: &E) -> GURL {
        self.gaia_origin.get_url(env)
    }

    /// The URL of the Chrome sync keys retrieval, for an account. The C++
    /// `SigninChromeSyncKeysRetrievalUrl()`.
    pub fn signin_chrome_sync_keys_retrieval_url_for_account<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        account_index: usize,
    ) -> GURL {
        if !env.sync_keys_url_uses_account_index() {
            return self.signin_chrome_sync_keys_retrieval_url.clone();
        }
        env.append_query_parameter(
            &self.signin_chrome_sync_keys_retrieval_url,
            "authuser",
            &account_index.to_string(),
        )
    }

    /// The URL of the Chrome passkey unlock, for an account. The C++
    /// `SigninChromePasskeyUnlockUrl()`.
    pub fn signin_chrome_passkey_unlock_url_for_account<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        account_index: usize,
    ) -> GURL {
        env.append_query_parameter(
            &self.signin_chrome_passkey_unlock_url,
            "authuser",
            &account_index.to_string(),
        )
    }

    /// The `kdi` parameter of the passkey unlock URL. The C++
    /// `signin_chrome_passkey_unlock_kdi_parameter()`.
    pub fn signin_chrome_passkey_unlock_kdi_parameter(&self) -> &'static str {
        PASSKEY_UNLOCK_URL_KDI_PARAMETER
    }

    /// The URL of the Chrome sync keys recoverability degraded page, for an
    /// account. The C++ `SigninChromeSyncKeysRecoverabilityDegradedUrl()`.
    pub fn signin_chrome_sync_keys_recoverability_degraded_url_for_account<
        E: GaiaUrlEnvironment,
    >(
        &self,
        env: &E,
        account_index: usize,
    ) -> GURL {
        if !env.sync_keys_url_uses_account_index() {
            return self
                .signin_chrome_sync_keys_recoverability_degraded_url
                .clone();
        }
        env.append_query_parameter(
            &self.signin_chrome_sync_keys_recoverability_degraded_url,
            "authuser",
            &account_index.to_string(),
        )
    }

    /// The URL of the desktop embedded passkey unlock, for an account. The C++
    /// `SigninChromePasskeyUnlockDesktopEmbeddedUrl()`.
    pub fn signin_chrome_passkey_unlock_desktop_embedded_url_for_account<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        account_index: usize,
    ) -> GURL {
        env.append_query_parameter(
            &self.signin_chrome_passkey_unlock_desktop_embedded_url,
            "authuser",
            &account_index.to_string(),
        )
    }

    /// The URL that lists the accounts, with a source. The C++
    /// `ListAccountsURLWithSource()`.
    pub fn list_accounts_url_with_source<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        source: &str,
    ) -> GURL {
        if source.is_empty() {
            return self.list_accounts_url.clone();
        }
        let query = self.list_accounts_url.get_query();
        let mut params = format!("?gpsia=1&source={}&", source).into_bytes();
        params.extend_from_slice(&query);
        self.list_accounts_url.resolve(env, params.as_slice())
    }

    /// The URL that logs out, with a source. The C++ `LogOutURLWithSource()`.
    pub fn log_out_url_with_source<E: GaiaUrlEnvironment>(&self, env: &E, source: &str) -> GURL {
        let blank_page = self.blank_page_url.spec();
        let mut params = if source.is_empty() {
            b"?continue=".to_vec()
        } else {
            format!("?source={}&continue=", source).into_bytes()
        };
        params.extend_from_slice(blank_page);
        self.service_logout_url.resolve(env, params.as_slice())
    }

    /// The URL that gets the connection info, with a source. The C++
    /// `GetCheckConnectionInfoURLWithSource()`.
    pub fn get_check_connection_info_url_with_source<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        source: &str,
    ) -> GURL {
        if source.is_empty() {
            return self.get_check_connection_info_url.clone();
        }
        self.get_check_connection_info_url
            .resolve(env, format!("?source={}", source).as_bytes())
    }

    /// The URL that logs out and then continues to `continue_url`. The C++
    /// `LogOutURLWithContinueURL()`. An invalid `continue_url` continues to the
    /// Gaia URL.
    pub fn log_out_url_with_continue_url<E: GaiaUrlEnvironment>(
        &self,
        env: &E,
        continue_url: &GURL,
    ) -> GURL {
        let mut params = b"?continue=".to_vec();
        if continue_url.is_valid() {
            params.extend_from_slice(continue_url.spec());
        } else {
            params.extend_from_slice(DEFAULT_GAIA_URL.as_bytes());
        }
        self.service_logout_url.resolve(env, params.as_slice())
    }

    /// Returns true if the Gaia origin is the default one. The C++
    /// `IsUsingDefaultGaiaOrigin()`.
    pub fn is_using_default_gaia_origin<E: GaiaUrlEnvironment>(&self, env: &E) -> bool {
        let default_origin = Origin::create(env, &parse_url(env, DEFAULT_GAIA_URL));
        self.gaia_origin.is_same_origin_with(&default_origin)
    }

    /// The OAuth2 client ID of the main Chrome client. The C++
    /// `oauth2_chrome_client_id()`.
    pub fn oauth2_chrome_client_id<'a, E: GaiaUrlEnvironment>(&self, env: &'a E) -> &'a str {
        env.oauth2_chrome_client_id()
    }

    /// The OAuth2 client secret of the main Chrome client. The C++
    /// `oauth2_chrome_client_secret()`.
    pub fn oauth2_chrome_client_secret<'a, E: GaiaUrlEnvironment>(&self, env: &'a E) -> &'a str {
        env.oauth2_chrome_client_secret()
    }
}

thread_local! {
    /// The process singleton of `GaiaUrls::GetInstance()`, made on first use.
    /// It is per thread, because [`GaiaUrls`] is not `Sync`.
    static GAIA_URLS_INSTANCE: std::cell::RefCell<Option<std::rc::Rc<GaiaUrls>>> =
        const { std::cell::RefCell::new(None) };
    /// `g_instance_for_testing`: replaces the singleton while it is set.
    static GAIA_URLS_INSTANCE_FOR_TESTING: std::cell::RefCell<Option<std::rc::Rc<GaiaUrls>>> =
        const { std::cell::RefCell::new(None) };
}

/// `GaiaUrls::GetInstance()`. Returns the instance set with
/// [`set_gaia_urls_instance_for_testing`] if there is one. Otherwise it returns
/// the singleton of this thread, which is created from `env` the first time
/// and then kept, as the C++ `base::Singleton` does. Later calls ignore `env`.
///
/// The C++ returns a raw pointer that stays valid. Here the caller gets a
/// shared handle to the same value.
pub fn get_gaia_urls_instance<E: GaiaUrlEnvironment>(env: &E) -> std::rc::Rc<GaiaUrls> {
    if let Some(urls) = GAIA_URLS_INSTANCE_FOR_TESTING.with(|slot| slot.borrow().clone()) {
        return urls;
    }
    GAIA_URLS_INSTANCE.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| std::rc::Rc::new(GaiaUrls::new(env)))
            .clone()
    })
}

/// `GaiaUrls::SetInstanceForTesting()`. Replaces the instance that
/// [`get_gaia_urls_instance`] returns on this thread. Pass `None` to reset it.
pub fn set_gaia_urls_instance_for_testing(gaia_urls: Option<std::rc::Rc<GaiaUrls>>) {
    GAIA_URLS_INSTANCE_FOR_TESTING.with(|slot| *slot.borrow_mut() = gaia_urls);
}
