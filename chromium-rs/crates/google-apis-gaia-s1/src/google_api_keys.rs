// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/google_api_keys.h` and `google_apis/google_api_keys.cc`: the
//! API keys and the OAuth2 clients of the Google APIs.
//!
//! The C++ functions read a process-wide `ApiKeyCache`. That class is in
//! `google_apis/api_key_cache.h`, which is not ported yet, so here the caller
//! supplies the cache as a value of the [`ApiKeyCache`] trait, and each
//! function takes it as its first argument.

/// The URL that explains how to get API keys. The C++
/// `kAPIKeysDevelopersHowToURL`.
pub const API_KEYS_DEVELOPERS_HOW_TO_URL: &str =
    "https://www.chromium.org/developers/how-tos/api-keys";

/// The OAuth2 clients of the Google APIs. The C++ `OAuth2Client` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OAuth2Client {
    /// Several different features use this client.
    ClientMain = 0,
    /// The remoting client.
    ClientRemoting = 1,
    /// The remoting host client.
    ClientRemotingHost = 2,
}

/// The number of OAuth2 clients. The C++ `CLIENT_NUM_ITEMS`.
pub const CLIENT_NUM_ITEMS: usize = 3;

/// The process-wide API key cache, as the C++ `ApiKeyCache` class exposes it to
/// these functions. The cache is in `google_apis/api_key_cache.h`.
pub trait ApiKeyCache {
    /// Returns true if an API key is configured. The C++
    /// `ApiKeyCache::HasAPIKeyConfigured()`.
    fn has_api_key_configured(&self) -> bool;

    /// The API key of the stable channel. The C++ `api_key()`.
    fn api_key(&self) -> &str;

    /// The API key of the other channels. The C++ `api_key_non_stable()`.
    fn api_key_non_stable(&self) -> &str;

    /// The API key of remoting. The C++ `api_key_remoting()`.
    fn api_key_remoting(&self) -> &str;

    /// The API key of SODA. The C++ `api_key_soda()`.
    fn api_key_soda(&self) -> &str;

    /// The API key of partial translate. The C++ `api_key_partial_translate()`.
    fn api_key_partial_translate(&self) -> &str;

    /// The API key of sharing. The C++ `api_key_sharing()`. ChromeOS only.
    fn api_key_sharing(&self) -> &str;

    /// The API key of read aloud. The C++ `api_key_read_aloud()`. ChromeOS only.
    fn api_key_read_aloud(&self) -> &str;

    /// The API key of Fresnel. The C++ `api_key_fresnel()`. ChromeOS only.
    fn api_key_fresnel(&self) -> &str;

    /// The API key of Boca. The C++ `api_key_boca()`. ChromeOS only.
    fn api_key_boca(&self) -> &str;

    /// The API key of the ChromeOS system geolocation. The C++
    /// `api_key_cros_system_geo()`. ChromeOS only.
    fn api_key_cros_system_geo(&self) -> &str;

    /// The API key of the ChromeOS Chrome geolocation. The C++
    /// `api_key_cros_chrome_geo()`. ChromeOS only.
    fn api_key_cros_chrome_geo(&self) -> &str;

    /// The certificate of the CDM server. The C++ `cdm_server_certificate()`.
    fn cdm_server_certificate(&self) -> &str;

    /// The metrics key. The C++ `metrics_key()`.
    fn metrics_key(&self) -> &str;

    /// Returns true if an OAuth2 client is configured. The C++
    /// `ApiKeyCache::HasOAuthClientConfigured()`.
    fn has_oauth_client_configured(&self) -> bool;

    /// The client ID of `client`. The C++ `GetClientID()`.
    fn get_client_id(&self, client: OAuth2Client) -> &str;

    /// The client secret of `client`. The C++ `GetClientSecret()`.
    fn get_client_secret(&self, client: OAuth2Client) -> &str;

    /// Returns true if the API key of Google Chrome is used. The C++
    /// `ApiKeyCache::IsGoogleChromeAPIKeyUsed()`.
    fn is_google_chrome_api_key_used(&self) -> bool;

    /// Sets the API key. The C++ `set_api_key()`.
    fn set_api_key(&mut self, api_key: &str);

    /// Sets the client ID of `client`. The C++ `SetClientID()`.
    fn set_client_id(&mut self, client: OAuth2Client, client_id: &str);

    /// Sets the client secret of `client`. The C++ `SetClientSecret()`.
    fn set_client_secret(&mut self, client: OAuth2Client, client_secret: &str);
}

/// Returns true if an API key is configured. The C++ `HasAPIKeyConfigured()`.
pub fn has_api_key_configured(cache: &dyn ApiKeyCache) -> bool {
    cache.has_api_key_configured()
}

/// Returns the API key for a channel. The C++ `GetAPIKey(version_info::Channel)`
/// takes the channel. `is_stable_channel` is true for the stable channel, which
/// has the main key.
pub fn get_api_key_for_channel(cache: &dyn ApiKeyCache, is_stable_channel: bool) -> &str {
    if is_stable_channel {
        cache.api_key()
    } else {
        cache.api_key_non_stable()
    }
}

/// Returns the API key of the stable channel. The C++ `GetAPIKey()`.
pub fn get_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key()
}

/// Returns the API key of remoting. The C++ `GetRemotingAPIKey()`.
pub fn get_remoting_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_remoting()
}

/// Returns the API key of SODA. The C++ `GetSodaAPIKey()`.
pub fn get_soda_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_soda()
}

/// Returns the API key of partial translate. The C++
/// `GetPartialTranslateAPIKey()`.
pub fn get_partial_translate_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_partial_translate()
}

/// Returns the API key of sharing. The C++ `GetSharingAPIKey()`. ChromeOS only.
pub fn get_sharing_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_sharing()
}

/// Returns the API key of read aloud. The C++ `GetReadAloudAPIKey()`. ChromeOS
/// only.
pub fn get_read_aloud_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_read_aloud()
}

/// Returns the API key of Fresnel. The C++ `GetFresnelAPIKey()`. ChromeOS only.
pub fn get_fresnel_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_fresnel()
}

/// Returns the API key of Boca. The C++ `GetBocaAPIKey()`. ChromeOS only.
pub fn get_boca_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_boca()
}

/// Returns the API key of the ChromeOS system geolocation. The C++
/// `GetCrosSystemGeoAPIKey()`. ChromeOS only.
pub fn get_cros_system_geo_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_cros_system_geo()
}

/// Returns the API key of the ChromeOS Chrome geolocation. The C++
/// `GetCrosChromeGeoAPIKey()`. ChromeOS only.
pub fn get_cros_chrome_geo_api_key(cache: &dyn ApiKeyCache) -> &str {
    cache.api_key_cros_chrome_geo()
}

/// Returns the certificate of the CDM server. The C++
/// `GetCdmServerCertificate()`.
pub fn get_cdm_server_certificate(cache: &dyn ApiKeyCache) -> &str {
    cache.cdm_server_certificate()
}

/// Returns the metrics key. The C++ `GetMetricsKey()`.
pub fn get_metrics_key(cache: &dyn ApiKeyCache) -> &str {
    cache.metrics_key()
}

/// Returns true if an OAuth2 client is configured. The C++
/// `HasOAuthClientConfigured()`.
pub fn has_oauth_client_configured(cache: &dyn ApiKeyCache) -> bool {
    cache.has_oauth_client_configured()
}

/// Returns the client ID of an OAuth2 client. The C++ `GetOAuth2ClientID()`.
pub fn get_oauth2_client_id(cache: &dyn ApiKeyCache, client: OAuth2Client) -> &str {
    cache.get_client_id(client)
}

/// Returns the client secret of an OAuth2 client. The C++
/// `GetOAuth2ClientSecret()`.
pub fn get_oauth2_client_secret(cache: &dyn ApiKeyCache, client: OAuth2Client) -> &str {
    cache.get_client_secret(client)
}

/// Returns true if the API key of Google Chrome is used. The C++
/// `IsGoogleChromeAPIKeyUsed()`.
pub fn is_google_chrome_api_key_used(cache: &dyn ApiKeyCache) -> bool {
    cache.is_google_chrome_api_key_used()
}

/// Overrides the API key. The C++ `InitializeAndOverrideAPIKey()`, which
/// applies to the cache that the caller holds.
pub fn initialize_and_override_api_key(cache: &mut dyn ApiKeyCache, api_key: &str) {
    cache.set_api_key(api_key);
}

/// Overrides the API key and the client of every OAuth2 client. The C++
/// `InitializeAndOverrideAPIKeyAndOAuthClient()`.
pub fn initialize_and_override_api_key_and_oauth_client(
    cache: &mut dyn ApiKeyCache,
    api_key: &str,
    client_id: &str,
    client_secret: &str,
) {
    cache.set_api_key(api_key);
    for client in [
        OAuth2Client::ClientMain,
        OAuth2Client::ClientRemoting,
        OAuth2Client::ClientRemotingHost,
    ] {
        cache.set_client_id(client, client_id);
        cache.set_client_secret(client, client_secret);
    }
}

thread_local! {
    /// `g_api_key_cache_instance`. The cache is per thread, because a trait
    /// object of the caller's type need not be `Sync`. It is empty until the
    /// first use, which makes the default cache.
    static API_KEY_CACHE_INSTANCE: std::cell::RefCell<Option<Box<dyn ApiKeyCache>>> =
        const { std::cell::RefCell::new(None) };
}

/// Returned when the process-wide cache already exists, where the C++
/// `InitializeApiKeyCacheInstance()` would fail its `CHECK_IS_TEST()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiKeyCacheAlreadyInitialized;

/// Runs `f` on the process-wide API key cache of this thread, the cache that
/// `GetApiKeyCacheInstance()` returns. If there is none yet, `defaults` makes
/// it first, as `CreateLeakyApiKeyCacheInstance()` does with the build-time
/// keys. The caller supplies `defaults`, because the default keys are in
/// `default_api_keys.h`, which is not ported.
///
/// The C++ returns a reference that lives for the whole process. Here the
/// cache is used inside `f`. Returns `None` without running `f` if the cache
/// is already in use, that is, when `f` calls this function again.
pub fn get_api_key_cache_instance<R>(
    defaults: impl FnOnce() -> Box<dyn ApiKeyCache>,
    f: impl FnOnce(&mut dyn ApiKeyCache) -> R,
) -> Option<R> {
    API_KEY_CACHE_INSTANCE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let cache = slot.get_or_insert_with(defaults);
        Some(f(cache.as_mut()))
    })
}

/// `InitializeApiKeyCacheInstance()`: makes the process-wide cache, with the
/// defaults that `defaults` gives, and runs `f` on it. The C++ allows this only
/// before the cache exists, so this returns [`ApiKeyCacheAlreadyInitialized`]
/// when it does. The C++ `CHECK_IS_TEST()` is not done here.
pub fn initialize_api_key_cache_instance<R>(
    defaults: impl FnOnce() -> Box<dyn ApiKeyCache>,
    f: impl FnOnce(&mut dyn ApiKeyCache) -> R,
) -> Result<R, ApiKeyCacheAlreadyInitialized> {
    let already = API_KEY_CACHE_INSTANCE
        .with(|slot| slot.try_borrow().map(|slot| slot.is_some()).unwrap_or(true));
    if already {
        return Err(ApiKeyCacheAlreadyInitialized);
    }
    get_api_key_cache_instance(defaults, f).ok_or(ApiKeyCacheAlreadyInitialized)
}

/// Replaces the process-wide cache of this thread with `api_key_cache`, for
/// tests. The C++ `SetScopedApiKeyCacheForTesting()`. The previous cache, or
/// the lack of one, comes back when the returned guard is dropped.
pub fn set_scoped_api_key_cache_for_testing(
    api_key_cache: Box<dyn ApiKeyCache>,
) -> ScopedApiKeyCache {
    let previous = API_KEY_CACHE_INSTANCE.with(|slot| match slot.try_borrow_mut() {
        Ok(mut slot) => slot.replace(api_key_cache),
        Err(_) => None,
    });
    ScopedApiKeyCache { previous }
}

/// Restores the process-wide API key cache when dropped. The C++
/// `base::ScopedClosureRunner` from `SetScopedApiKeyCacheForTesting()`.
#[must_use]
pub struct ScopedApiKeyCache {
    previous: Option<Box<dyn ApiKeyCache>>,
}

impl Drop for ScopedApiKeyCache {
    fn drop(&mut self) {
        let previous = self.previous.take();
        API_KEY_CACHE_INSTANCE.with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut() {
                *slot = previous;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cache with fixed values, for the tests of the accessors.
    #[derive(Default)]
    struct FixedCache {
        api_key: String,
        client_ids: [String; CLIENT_NUM_ITEMS],
        client_secrets: [String; CLIENT_NUM_ITEMS],
    }

    fn index(client: OAuth2Client) -> usize {
        client as usize
    }

    impl ApiKeyCache for FixedCache {
        fn has_api_key_configured(&self) -> bool {
            !self.api_key.is_empty()
        }
        fn api_key(&self) -> &str {
            &self.api_key
        }
        fn api_key_non_stable(&self) -> &str {
            "non-stable"
        }
        fn api_key_remoting(&self) -> &str {
            "remoting"
        }
        fn api_key_soda(&self) -> &str {
            "soda"
        }
        fn api_key_partial_translate(&self) -> &str {
            "partial"
        }
        fn api_key_sharing(&self) -> &str {
            "sharing"
        }
        fn api_key_read_aloud(&self) -> &str {
            "read-aloud"
        }
        fn api_key_fresnel(&self) -> &str {
            "fresnel"
        }
        fn api_key_boca(&self) -> &str {
            "boca"
        }
        fn api_key_cros_system_geo(&self) -> &str {
            "system-geo"
        }
        fn api_key_cros_chrome_geo(&self) -> &str {
            "chrome-geo"
        }
        fn cdm_server_certificate(&self) -> &str {
            "cert"
        }
        fn metrics_key(&self) -> &str {
            "metrics"
        }
        fn has_oauth_client_configured(&self) -> bool {
            !self.client_ids[0].is_empty()
        }
        fn get_client_id(&self, client: OAuth2Client) -> &str {
            &self.client_ids[index(client)]
        }
        fn get_client_secret(&self, client: OAuth2Client) -> &str {
            &self.client_secrets[index(client)]
        }
        fn is_google_chrome_api_key_used(&self) -> bool {
            false
        }
        fn set_api_key(&mut self, api_key: &str) {
            self.api_key = api_key.to_string();
        }
        fn set_client_id(&mut self, client: OAuth2Client, client_id: &str) {
            self.client_ids[index(client)] = client_id.to_string();
        }
        fn set_client_secret(&mut self, client: OAuth2Client, client_secret: &str) {
            self.client_secrets[index(client)] = client_secret.to_string();
        }
    }

    #[test]
    fn api_key_accessors_return_the_cache_values() {
        let cache = FixedCache {
            api_key: "key".to_string(),
            ..FixedCache::default()
        };
        assert!(has_api_key_configured(&cache));
        assert_eq!(get_api_key(&cache), "key");
        assert_eq!(get_api_key_for_channel(&cache, true), "key");
        assert_eq!(get_api_key_for_channel(&cache, false), "non-stable");
        assert_eq!(get_remoting_api_key(&cache), "remoting");
        assert_eq!(get_metrics_key(&cache), "metrics");
    }

    #[test]
    fn no_api_key_is_not_configured() {
        assert!(!has_api_key_configured(&FixedCache::default()));
        assert!(!has_oauth_client_configured(&FixedCache::default()));
    }

    #[test]
    fn override_sets_the_key_and_every_client() {
        let mut cache = FixedCache::default();
        initialize_and_override_api_key_and_oauth_client(&mut cache, "k", "id", "secret");
        assert_eq!(get_api_key(&cache), "k");
        for client in [
            OAuth2Client::ClientMain,
            OAuth2Client::ClientRemoting,
            OAuth2Client::ClientRemotingHost,
        ] {
            assert_eq!(get_oauth2_client_id(&cache, client), "id");
            assert_eq!(get_oauth2_client_secret(&cache, client), "secret");
        }
        assert!(has_oauth_client_configured(&cache));
    }

    #[test]
    fn override_of_the_key_alone_keeps_the_clients() {
        let mut cache = FixedCache::default();
        initialize_and_override_api_key(&mut cache, "only-key");
        assert_eq!(get_api_key(&cache), "only-key");
        assert_eq!(get_oauth2_client_id(&cache, OAuth2Client::ClientMain), "");
    }

    #[test]
    fn how_to_url_is_the_chromium_url() {
        assert_eq!(
            API_KEYS_DEVELOPERS_HOW_TO_URL,
            "https://www.chromium.org/developers/how-tos/api-keys"
        );
    }

    /// A cache whose API key is the one given, for the singleton tests.
    struct KeyCache(String);

    impl ApiKeyCache for KeyCache {
        fn has_api_key_configured(&self) -> bool {
            !self.0.is_empty()
        }
        fn api_key(&self) -> &str {
            &self.0
        }
        fn api_key_non_stable(&self) -> &str {
            &self.0
        }
        fn api_key_remoting(&self) -> &str {
            ""
        }
        fn api_key_soda(&self) -> &str {
            ""
        }
        fn api_key_partial_translate(&self) -> &str {
            ""
        }
        fn api_key_sharing(&self) -> &str {
            ""
        }
        fn api_key_read_aloud(&self) -> &str {
            ""
        }
        fn api_key_fresnel(&self) -> &str {
            ""
        }
        fn api_key_boca(&self) -> &str {
            ""
        }
        fn api_key_cros_system_geo(&self) -> &str {
            ""
        }
        fn api_key_cros_chrome_geo(&self) -> &str {
            ""
        }
        fn cdm_server_certificate(&self) -> &str {
            ""
        }
        fn metrics_key(&self) -> &str {
            ""
        }
        fn has_oauth_client_configured(&self) -> bool {
            false
        }
        fn get_client_id(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn get_client_secret(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn is_google_chrome_api_key_used(&self) -> bool {
            false
        }
        fn set_api_key(&mut self, api_key: &str) {
            self.0 = api_key.to_string();
        }
        fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
        fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
    }

    #[test]
    fn singleton_is_made_once_and_then_kept() {
        let first = get_api_key_cache_instance(
            || Box::new(KeyCache("default".to_string())),
            |cache| cache.api_key().to_string(),
        );
        assert_eq!(first.as_deref(), Some("default"));
        let second = get_api_key_cache_instance(
            || Box::new(KeyCache("other".to_string())),
            |cache| cache.api_key().to_string(),
        );
        assert_eq!(second.as_deref(), Some("default"));
    }

    #[test]
    fn initialize_fails_when_the_cache_exists() {
        let _ = get_api_key_cache_instance(|| Box::new(KeyCache("a".to_string())), |_| ());
        let result =
            initialize_api_key_cache_instance(|| Box::new(KeyCache("b".to_string())), |_| ());
        assert_eq!(result, Err(ApiKeyCacheAlreadyInitialized));
    }

    #[test]
    fn scoped_override_is_restored_on_drop() {
        {
            let _scope = set_scoped_api_key_cache_for_testing(Box::new(KeyCache("test".into())));
            let key = get_api_key_cache_instance(
                || Box::new(KeyCache("default".to_string())),
                |cache| cache.api_key().to_string(),
            );
            assert_eq!(key.as_deref(), Some("test"));
        }
        // Dropping the guard puts back the state before it: the cache made
        // earlier in this thread, or none, which makes the default again.
        let key = get_api_key_cache_instance(
            || Box::new(KeyCache("default".to_string())),
            |cache| cache.api_key().to_string(),
        );
        assert!(matches!(key.as_deref(), Some("default") | Some("a")));
    }
}
