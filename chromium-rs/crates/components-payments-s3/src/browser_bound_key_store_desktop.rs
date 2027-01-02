// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/content/browser_binding/browser_bound_key_store_desktop.cc`
//! and the class of its header, `BrowserBoundKeyStoreDesktop`.
//!
//! `crypto::UnexportableKeyProvider` is in no crate. The calls that the store
//! makes on it are the trait [`UnexportableKeyProvider`], with the stateful
//! part as [`StatefulUnexportableKeyProvider`]. The store makes no call on the
//! signing key, so the key is an associated type that the store only passes on.
//!
//! The C++ `base::UmaHistogramTimes` calls write to the [`Histograms`] given to
//! the store, in milliseconds. `base::ElapsedTimer` reads the [`TickClock`]
//! given to the store. The factory uses [`SystemTickClock`], which is
//! monotonic time since the clock was made.
//!
//! The store is held in an `Rc`, not a `scoped_refptr`, since it is used on one
//! thread.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s5::public_key_credential_params::CredentialInfo;
use third_party_api::crypto::SignatureKind;

use crate::browser_bound_key_store::{BrowserBoundKeyStore, Config, CredentialInfoList};

/// `kGetKeyLatencyHistogramName`.
const GET_KEY_LATENCY_HISTOGRAM_NAME: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.GetKeyLatency";
/// `kCreateKeyLatencyHistogramName`.
const CREATE_KEY_LATENCY_HISTOGRAM_NAME: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.CreateKeyLatency";
/// `kDeviceSupportsHardwareKeysLatencyHistogramName`.
const DEVICE_SUPPORTS_HARDWARE_KEYS_LATENCY_HISTOGRAM_NAME: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStore.DeviceSupportsHardwareKeysLatency";

/// Whether this platform has hardware-backed browser bound keys. The Linux and
/// ChromeOS branch of `GetDeviceSupportsHardwareKeys()` says false. The macOS
/// and Windows branches are other-system.
const HARDWARE_KEYS_ON_THIS_PLATFORM: bool = false;

/// `crypto::UnexportableKeyProvider::FromWrappedSigningKeySlowly` and the other
/// calls that the store makes on the platform key provider.
pub trait UnexportableKeyProvider {
    /// `crypto::UnexportableSigningKey`. The store passes it on without a call.
    type SigningKey;

    /// `FromWrappedSigningKeySlowly(wrapped_key)`: the key, or `None` when it
    /// cannot be unwrapped.
    fn signing_key_from_wrapped_slowly(&self, wrapped_key: &[u8]) -> Option<Self::SigningKey>;

    /// `GenerateSigningKeySlowly(algorithms)`: a new key for one of the
    /// algorithms, or `None`.
    fn generate_signing_key_slowly(&self, algorithms: &[SignatureKind])
        -> Option<Self::SigningKey>;

    /// `AsStatefulUnexportableKeyProvider()`: the provider as a stateful one,
    /// when it is one.
    fn as_stateful_unexportable_key_provider(&self)
        -> Option<&dyn StatefulUnexportableKeyProvider>;

    /// `SelectAlgorithm(algorithms)`: the first algorithm the device can use.
    /// Used on Windows only.
    fn select_algorithm(&self, algorithms: &[SignatureKind]) -> Option<SignatureKind>;
}

/// `crypto::StatefulUnexportableKeyProvider`.
pub trait StatefulUnexportableKeyProvider {
    /// `DeleteWrappedKeysSlowly(wrapped_keys)`.
    fn delete_wrapped_keys_slowly(&self, wrapped_keys: Vec<Vec<u8>>);
}

/// The monotonic clock of `base::TimeTicks::Now()`.
pub trait TickClock {
    /// `TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

/// The clock of the process: the time since this value was made.
#[derive(Debug)]
pub struct SystemTickClock {
    start: Instant,
}

impl Default for SystemTickClock {
    fn default() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl TickClock for SystemTickClock {
    fn now_ticks(&self) -> TimeTicks {
        let micros = i64::try_from(self.start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// The browser bound key that the store creates: the part of
/// `BrowserBoundKeyDesktop` that the store needs, which holds the signing key.
/// The other methods of the class are in `browser_bound_key_desktop.cc`, which
/// is not in this slice.
#[derive(Debug)]
pub struct BrowserBoundKeyDesktop<K> {
    signing_key: K,
}

impl<K> BrowserBoundKeyDesktop<K> {
    /// `BrowserBoundKeyDesktop(std::unique_ptr<UnexportableSigningKey>)`.
    pub fn new(signing_key: K) -> Self {
        Self { signing_key }
    }

    /// `GetKeyForTesting()`.
    pub fn signing_key(&self) -> &K {
        &self.signing_key
    }
}

/// `BrowserBoundKeyStoreDesktop`.
pub struct BrowserBoundKeyStoreDesktop<P, C> {
    /// `key_provider_`: `None` when the platform has no provider.
    key_provider: Option<P>,
    /// `device_supports_hardware_keys_`: cached after the first call.
    device_supports_hardware_keys: Cell<Option<bool>>,
    clock: C,
    histograms: Histograms,
}

impl<P, C> BrowserBoundKeyStoreDesktop<P, C>
where
    P: UnexportableKeyProvider,
    C: TickClock,
{
    /// `BrowserBoundKeyStoreDesktop(key_provider)`.
    pub fn new(key_provider: Option<P>, clock: C, histograms: Histograms) -> Self {
        Self {
            key_provider,
            device_supports_hardware_keys: Cell::new(None),
            clock,
            histograms,
        }
    }

    /// `base::ElapsedTimer::Elapsed()`: the time since `start`.
    fn elapsed_since(&self, start: TimeTicks) -> TimeDelta {
        self.clock.now_ticks() - start
    }

    /// `base::UmaHistogramTimes(name, latency)`: records milliseconds.
    fn record_time(&self, name: &str, latency: TimeDelta) {
        self.histograms.record(name, latency.in_millis());
    }
}

/// The signature algorithm of a COSE identifier of `allowed_credentials`, for a
/// new key. `None` for the algorithms that this store does not use.
fn signature_kind_for(algorithm: i32) -> Option<SignatureKind> {
    if algorithm == CoseAlgorithmIdentifier::Rs256 as i32 {
        Some(SignatureKind::RsaPkcs1Sha256)
    } else if algorithm == CoseAlgorithmIdentifier::Es256 as i32 {
        Some(SignatureKind::EcdsaSha256)
    } else {
        None
    }
}

impl<P, C> BrowserBoundKeyStore for BrowserBoundKeyStoreDesktop<P, C>
where
    P: UnexportableKeyProvider,
    C: TickClock,
{
    type BrowserBoundKey = BrowserBoundKeyDesktop<P::SigningKey>;

    /// `GetOrCreateBrowserBoundKeyForCredentialId(credential_id,
    /// allowed_credentials)`: the existing key, else a new one.
    fn get_or_create_browser_bound_key_for_credential_id(
        &self,
        credential_id: &[u8],
        allowed_credentials: &CredentialInfoList,
    ) -> Option<Box<Self::BrowserBoundKey>> {
        let key_provider = self.key_provider.as_ref()?;

        let get_key_start = self.clock.now_ticks();
        let key = key_provider.signing_key_from_wrapped_slowly(credential_id);
        let get_key_latency = self.elapsed_since(get_key_start);
        if let Some(signing_key) = key {
            self.record_time(
                &format!("{GET_KEY_LATENCY_HISTOGRAM_NAME}.KeyFound"),
                get_key_latency,
            );
            return Some(Box::new(BrowserBoundKeyDesktop::new(signing_key)));
        }
        // The latency is recorded once: a found key returns above.
        self.record_time(
            &format!("{GET_KEY_LATENCY_HISTOGRAM_NAME}.KeyNotFound"),
            get_key_latency,
        );

        // No existing key, create a new one.
        let create_key_start = self.clock.now_ticks();
        let algorithms: Vec<SignatureKind> = allowed_credentials
            .iter()
            .filter_map(|credential: &CredentialInfo| signature_kind_for(credential.algorithm))
            .collect();
        let key = key_provider.generate_signing_key_slowly(&algorithms);
        self.record_time(
            CREATE_KEY_LATENCY_HISTOGRAM_NAME,
            self.elapsed_since(create_key_start),
        );
        let signing_key = key?;
        Some(Box::new(BrowserBoundKeyDesktop::new(signing_key)))
    }

    /// `DeleteBrowserBoundKey(bbk_id)`: deletes the wrapped key, when the
    /// provider is stateful.
    fn delete_browser_bound_key(&self, bbk_id: Vec<u8>) {
        let stateful = self
            .key_provider
            .as_ref()
            .and_then(|provider| provider.as_stateful_unexportable_key_provider());
        if let Some(stateful_provider) = stateful {
            stateful_provider.delete_wrapped_keys_slowly(vec![bbk_id]);
        }
    }

    /// `GetDeviceSupportsHardwareKeys()`: computed once, then cached.
    fn get_device_supports_hardware_keys(&self) -> bool {
        if let Some(cached) = self.device_supports_hardware_keys.get() {
            return cached;
        }
        // Only the latency of the first call is recorded.
        let start = self.clock.now_ticks();
        let supported = HARDWARE_KEYS_ON_THIS_PLATFORM;
        self.device_supports_hardware_keys.set(Some(supported));
        let name = if supported {
            ".Supported"
        } else {
            ".NotSupported"
        };
        self.record_time(
            &format!("{DEVICE_SUPPORTS_HARDWARE_KEYS_LATENCY_HISTOGRAM_NAME}{name}"),
            self.elapsed_since(start),
        );
        supported
    }
}

/// `GetBrowserBoundKeyStoreInstance(config)`. The platform provider comes from
/// `get_key_provider`, which the platform supplies: the C++ factory calls
/// `crypto::GetUnexportableKeyProvider`, which is in no crate. Linux and ChromeOS
/// pass no provider options, so the config only goes to that function.
pub fn get_browser_bound_key_store_instance<P, F>(
    config: Config,
    histograms: Histograms,
    get_key_provider: F,
) -> Rc<BrowserBoundKeyStoreDesktop<P, SystemTickClock>>
where
    P: UnexportableKeyProvider,
    F: FnOnce(&Config) -> Option<P>,
{
    let key_provider = get_key_provider(&config);
    Rc::new(BrowserBoundKeyStoreDesktop::new(
        key_provider,
        SystemTickClock::default(),
        histograms,
    ))
}

#[cfg(test)]
mod unittest;
