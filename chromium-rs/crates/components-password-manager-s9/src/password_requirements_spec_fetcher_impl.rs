// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/generation/password_requirements_spec_fetcher_impl.{h,cc}`.
//!
//! The fetcher downloads the shard file of an origin's hash prefix, parses it,
//! and gives each waiting caller its spec. Lookups for one prefix are batched:
//! a second `fetch` for the same prefix waits for the first download.
//!
//! The network request is a [`SpecDownloader`] supplied by the caller, and the
//! MD5 hash is the [`ObsoletePrimitives`] trait, since no crate here has
//! either. The timeout is a task on a [`TaskQueue`]. The public suffix list is
//! the [`SuffixSet`] that the caller passes in.
//!
//! Callbacks are held through a `Weak` pointer to the fetcher's state. A
//! callback that destroys the fetcher stops the batch, as in C++.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::components::autofill::core::browser::proto::password_requirements::PasswordRequirementsSpec;
use chromium_proto::components::autofill::core::browser::proto::password_requirements_shard::PasswordRequirementsShard;
use chromium_proto::wire::Message;
use components_password_manager_s2::browser::generation::password_requirements_spec_fetcher::{
    FetchCallback, PasswordRequirementsSpecFetcher,
};
use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter, SuffixSet,
};
use net_base_s2::net_error_list::OK;
use url_parse_s1::{gurl, Url};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// The result of a fetch. The C++ code lists these for histograms, but
/// `TriggerCallback` does not record them, so the callback only gets the spec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultCode {
    /// Fetched spec file, parsed it, but found no entry for the origin.
    FoundNoSpec = 0,
    /// Fetched spec file, parsed it and found an entry.
    FoundSpec = 1,
    /// The origin is an IP address, not HTTP/HTTPS, or not a valid URL.
    ErrorInvalidOrigin = 2,
    /// Server responded with an empty document or an error code.
    ErrorFailedToFetch = 3,
    /// Server timed out.
    ErrorTimeout = 4,
    /// Server responded with a document but it could not be parsed.
    ErrorFailedToParse = 5,
    /// No URL loader configured for the PasswordRequirementsSpecFetcher.
    ErrorNoUrlLoader = 6,
}

impl ResultCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: ResultCode = ResultCode::ErrorNoUrlLoader;
}

/// The handle of a download in flight. Dropping it cancels the download, as
/// destroying the `SimpleURLLoader` does in C++.
pub type DownloadHandle = Box<dyn Any>;

/// The completion of a download: the body, or `None` if there is none, and the
/// net error code. The body is `None` for a failed request.
pub type DownloadCallback = Box<dyn FnOnce(Option<Vec<u8>>, i32)>;

/// The network calls that the fetcher makes: `SimpleURLLoader` with
/// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`, with credentials omitted.
///
/// The completion is called on the same thread, later than the call itself. It
/// is never called once the returned handle has been dropped.
pub trait SpecDownloader {
    /// Starts a GET request for `url`, without credentials, and reads the body
    /// without a size limit.
    fn download_to_string_of_unbounded_size(
        &self,
        url: &GURL,
        on_complete: DownloadCallback,
    ) -> DownloadHandle;
}

/// `MakeMd5HasherForPasswordRequirementsSpec`: the hasher for the file name.
pub fn make_md5_hasher_for_password_requirements_spec(primitives: &dyn ObsoletePrimitives) -> Md5 {
    Md5::new(primitives)
}

/// Hashes the eTLD+1 of `origin` with MD5 and returns the first two bytes of
/// the digest, as lower-case hex, with the first `prefix_length` bits kept. The
/// other bits are zero.
fn get_hash_prefix(
    primitives: &dyn ObsoletePrimitives,
    graph: &dyn SuffixSet,
    origin: &GURL,
    prefix_length: usize,
) -> String {
    debug_assert!(prefix_length <= 32);
    let deps = Url::default();
    let domain_and_registry = get_domain_and_registry_for_url(
        &deps,
        graph,
        origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    let mut md5 = make_md5_hasher_for_password_requirements_spec(primitives);
    md5.update(domain_and_registry.as_bytes());
    let mut digest = md5.finish();

    let mut remaining = prefix_length;
    for byte in digest.iter_mut() {
        if remaining >= 8 {
            remaining -= 8;
            continue;
        }
        // Keep the `remaining` most significant bits: clear the 8 - remaining
        // least significant ones. With nothing to keep, the mask is zero.
        let clear_bits = 8 - remaining;
        let low_mask = ((1u32 << clear_bits) - 1) as u8;
        *byte &= !low_mask;
        remaining = 0;
    }
    digest[..2]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

/// The URL on gstatic.com of the spec file for `hash_prefix`.
fn get_url_for_requirements_spec(version: i32, hash_prefix: &str) -> GURL {
    gurl(&format!(
        "https://www.gstatic.com/chrome/autofill/password_generation_specs/{version}/{hash_prefix}"
    ))
}

/// Calls `callback` with `spec`. The C++ `TriggerCallback` ignores `result`.
fn trigger_callback(callback: FetchCallback, _result: ResultCode, spec: &PasswordRequirementsSpec) {
    callback(spec);
}

/// A batch of callers that wait for one shard file.
#[derive(Default)]
struct LookupInFlight {
    /// The origin of each caller, with its callback, in the order of the calls.
    callbacks: Vec<(GURL, FetchCallback)>,
    /// The pending timeout task. Stopping the timer cancels it.
    download_timer: Option<TaskId>,
    /// The download. Dropping it cancels the download.
    download: Option<DownloadHandle>,
}

/// The state that callbacks reach through a `Weak` pointer.
struct Inner {
    /// `url_loader_factory_`: `None` when no URL loader is configured.
    url_loader: Option<Rc<dyn SpecDownloader>>,
    primitives: Rc<dyn ObsoletePrimitives>,
    graph: Rc<dyn SuffixSet>,
    queue: TaskQueue,
    /// A version counter for requirements specs. It is in the URL, so that
    /// clients do not keep using old cached data.
    version: i32,
    /// The number of bits of the hash that the file name keeps.
    prefix_length: usize,
    /// Timeout in milliseconds after which a download is cancelled.
    timeout: i32,
    /// The key is the file name without the URL prefix (for example "0000").
    lookups_in_flight: BTreeMap<String, LookupInFlight>,
}

impl Inner {
    /// `RemoveLookupInFlight`: takes out the entry for `hash_prefix`.
    fn remove_lookup_in_flight(&mut self, hash_prefix: &str) -> Option<LookupInFlight> {
        self.lookups_in_flight.remove(hash_prefix)
    }
}

impl Drop for Inner {
    /// Destroying a lookup stops its timer. Its download is dropped with it.
    fn drop(&mut self) {
        for lookup in self.lookups_in_flight.values_mut() {
            if let Some(timer) = lookup.download_timer.take() {
                self.queue.cancel(timer);
            }
        }
    }
}

/// A concrete [`PasswordRequirementsSpecFetcher`] that talks to the network
/// through a [`SpecDownloader`].
pub struct PasswordRequirementsSpecFetcherImpl {
    inner: Rc<RefCell<Inner>>,
}

impl PasswordRequirementsSpecFetcherImpl {
    /// The constructor. `url_loader` is `None` when no URL loader is
    /// configured. `graph` is the public suffix list. `queue` runs the
    /// timeouts.
    pub fn new(
        url_loader: Option<Rc<dyn SpecDownloader>>,
        primitives: Rc<dyn ObsoletePrimitives>,
        graph: Rc<dyn SuffixSet>,
        queue: TaskQueue,
        version: i32,
        prefix_length: usize,
        timeout: i32,
    ) -> Self {
        debug_assert!(version >= 0);
        debug_assert!(prefix_length <= 32);
        debug_assert!(timeout >= 0);
        Self {
            inner: Rc::new(RefCell::new(Inner {
                url_loader,
                primitives,
                graph,
                queue,
                version,
                prefix_length,
                timeout,
                lookups_in_flight: BTreeMap::new(),
            })),
        }
    }
}

impl PasswordRequirementsSpecFetcher for PasswordRequirementsSpecFetcherImpl {
    fn fetch(&mut self, origin: &GURL, callback: FetchCallback) {
        let deps = Url::default();
        let (url_loader, graph, primitives, version, prefix_length) = {
            let inner = self.inner.borrow();
            (
                inner.url_loader.clone(),
                inner.graph.clone(),
                inner.primitives.clone(),
                inner.version,
                inner.prefix_length,
            )
        };

        let Some(url_loader) = url_loader else {
            trigger_callback(
                callback,
                ResultCode::ErrorNoUrlLoader,
                &PasswordRequirementsSpec::default(),
            );
            return;
        };

        if !origin.is_valid()
            || origin.host_is_ip_address(&deps)
            || !origin.scheme_is_http_or_https()
        {
            trigger_callback(
                callback,
                ResultCode::ErrorInvalidOrigin,
                &PasswordRequirementsSpec::default(),
            );
            return;
        }

        // Canonicalize away trailing periods in the hostname.
        let mut canonicalized_origin = origin.clone();
        loop {
            let host = canonicalized_origin.host().to_vec();
            let Some((&last, _)) = host.split_last() else {
                break;
            };
            if last != b'.' {
                break;
            }
            let new_host = &host[..host.len() - 1];
            let next = {
                let mut replacements = Replacements::new(
                    canonicalized_origin.spec(),
                    canonicalized_origin.parsed_for_possibly_invalid_spec(),
                );
                replacements.set_host_str(new_host);
                canonicalized_origin.replace_components(&deps, &replacements)
            };
            canonicalized_origin = next;
        }

        let hash_prefix =
            get_hash_prefix(&*primitives, &*graph, &canonicalized_origin, prefix_length);

        // If a lookup is happening already, just register another callback.
        {
            let mut inner = self.inner.borrow_mut();
            if let Some(lookup) = inner.lookups_in_flight.get_mut(&hash_prefix) {
                lookup.callbacks.push((canonicalized_origin, callback));
                return;
            }
        }

        // Start another lookup otherwise. The entry is in place before the
        // download starts, so that a completion that runs at once finds it.
        let lookup = LookupInFlight {
            callbacks: vec![(canonicalized_origin.clone(), callback)],
            ..LookupInFlight::default()
        };
        self.inner
            .borrow_mut()
            .lookups_in_flight
            .insert(hash_prefix.clone(), lookup);

        let url = get_url_for_requirements_spec(version, &hash_prefix);
        let weak = Rc::downgrade(&self.inner);
        let prefix_for_completion = hash_prefix.clone();
        let handle = url_loader.download_to_string_of_unbounded_size(
            &url,
            Box::new(move |body: Option<Vec<u8>>, net_error: i32| {
                on_fetch_complete(&weak, &prefix_for_completion, body, net_error);
            }),
        );

        let (queue, timeout) = {
            let inner = self.inner.borrow();
            (inner.queue.clone(), inner.timeout)
        };
        let weak = Rc::downgrade(&self.inner);
        let prefix_for_timeout = hash_prefix.clone();
        let timer = queue.post_delayed(TimeDelta::from_millis(i64::from(timeout)), move || {
            on_fetch_timeout(&weak, &prefix_for_timeout)
        });

        // If the lookup already finished, the handle and the timer are
        // dropped here, which cancels them.
        let mut inner = self.inner.borrow_mut();
        if let Some(lookup) = inner.lookups_in_flight.get_mut(&hash_prefix) {
            lookup.download = Some(handle);
            lookup.download_timer = Some(timer);
            return;
        }
        drop(inner);
        queue.cancel(timer);
    }
}

/// `OnFetchComplete`: the network request ended, with a body or without one.
fn on_fetch_complete(
    weak: &Weak<RefCell<Inner>>,
    hash_prefix: &str,
    body: Option<Vec<u8>>,
    net_error: i32,
) {
    let Some(strong) = weak.upgrade() else {
        return;
    };
    let (lookup, queue) = {
        let mut inner = strong.borrow_mut();
        let lookup = inner.remove_lookup_in_flight(hash_prefix);
        (lookup, inner.queue.clone())
    };
    drop(strong);
    let Some(mut lookup) = lookup else {
        return;
    };
    if let Some(timer) = lookup.download_timer.take() {
        queue.cancel(timer);
    }
    let callbacks = std::mem::take(&mut lookup.callbacks);
    // The download itself is finished, so its handle can go.
    drop(lookup.download.take());

    let body = match body {
        Some(body) if net_error == OK => body,
        _ => {
            trigger_callback_to_all(
                weak,
                callbacks,
                ResultCode::ErrorFailedToFetch,
                &PasswordRequirementsSpec::default(),
            );
            return;
        }
    };

    let shard = match PasswordRequirementsShard::decode(&body) {
        Ok(shard) => shard,
        Err(_) => {
            trigger_callback_to_all(
                weak,
                callbacks,
                ResultCode::ErrorFailedToParse,
                &PasswordRequirementsSpec::default(),
            );
            return;
        }
    };

    let deps = Url::default();
    let graph = match weak.upgrade() {
        Some(strong) => {
            let graph = strong.borrow().graph.clone();
            graph
        }
        None => return,
    };
    for (origin, callback) in callbacks {
        if weak.upgrade().is_none() {
            return;
        }
        match find_spec(&shard.specs, &origin, &deps, &*graph) {
            Some(spec) => trigger_callback(callback, ResultCode::FoundSpec, spec),
            None => trigger_callback(
                callback,
                ResultCode::FoundNoSpec,
                &PasswordRequirementsSpec::default(),
            ),
        }
    }
}

/// Finds the spec for `origin` in `specs`. It looks up the canonical host
/// first, then strips the leading labels until the eTLD+1 is reached.
fn find_spec<'a>(
    specs: &'a BTreeMap<String, PasswordRequirementsSpec>,
    origin: &GURL,
    deps: &Url<'_>,
    graph: &dyn SuffixSet,
) -> Option<&'a PasswordRequirementsSpec> {
    let mut host = String::from_utf8_lossy(origin.host()).into_owned();
    if let Some(spec) = specs.get(&host) {
        return Some(spec);
    }
    let domain_and_registry = get_domain_and_registry_for_url(
        deps,
        graph,
        origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    while !host.is_empty() && host != domain_and_registry {
        let Some(dot) = host.find('.') else {
            break;
        };
        host = host[dot + 1..].to_owned();
        if let Some(spec) = specs.get(&host) {
            return Some(spec);
        }
    }
    None
}

/// `OnFetchTimeout`: the timer of the lookup fired before the download ended.
fn on_fetch_timeout(weak: &Weak<RefCell<Inner>>, hash_prefix: &str) {
    let Some(strong) = weak.upgrade() else {
        return;
    };
    let lookup = strong.borrow_mut().remove_lookup_in_flight(hash_prefix);
    drop(strong);
    let Some(mut lookup) = lookup else {
        return;
    };
    // The timer that fired is done, so there is nothing to cancel.
    lookup.download_timer = None;
    let callbacks = std::mem::take(&mut lookup.callbacks);
    trigger_callback_to_all(
        weak,
        callbacks,
        ResultCode::ErrorTimeout,
        &PasswordRequirementsSpec::default(),
    );
}

/// `TriggerCallbackToAll`: calls every callback in order. It stops early when
/// the fetcher is destroyed by one of them.
fn trigger_callback_to_all(
    weak: &Weak<RefCell<Inner>>,
    callbacks: Vec<(GURL, FetchCallback)>,
    result: ResultCode,
    spec: &PasswordRequirementsSpec,
) {
    for (_origin, callback) in callbacks {
        if weak.upgrade().is_none() {
            return;
        }
        trigger_callback(callback, result, spec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use crypto_s1::primitives::HashState;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE as HTTP_FAILURE;
    use third_party_api::icu::Idna;

    /// The URL prefix of the spec files, as the C++ test has it.
    const SERVER_URL: &str = "https://www.gstatic.com/chrome/autofill/password_generation_specs/";

    /// The HTTP status code of the C++ test's `net::HTTP_OK`.
    const HTTP_OK: u16 = 200;
    /// The HTTP status code of the C++ test's `net::HTTP_NOT_FOUND`.
    const HTTP_NOT_FOUND: u16 = 404;

    /// The suffixes of the test: the C++ test uses the public suffix list,
    /// and these tests only use `.com` hosts.
    fn test_graph() -> Rc<dyn SuffixSet> {
        Rc::new(RuleList::new(&["com"], &[]))
    }

    /// The MD5 of the test, as a test-only reference. It has no effect
    /// outside the tests.
    struct ReferenceMd5Primitives;

    /// The MD5 hash state of [`ReferenceMd5Primitives`]: it collects the input
    /// and computes the digest at the end.
    #[derive(Clone)]
    struct ReferenceMd5State {
        data: Vec<u8>,
    }

    impl HashState for ReferenceMd5State {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            reference_md5(&self.data).to_vec()
        }
        fn digest_size(&self) -> usize {
            16
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    impl ObsoletePrimitives for ReferenceMd5Primitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            panic!("SHA-1 is not used by these tests")
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceMd5State { data: Vec::new() })
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The IDNA of the tests: the lower-case form of each label, and Punycode
    /// (RFC 3492) for a label that is not ASCII. The C++ test uses ICU for this.
    struct PunycodeIdna;

    impl Idna for PunycodeIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            let text = String::from_utf16(host).ok()?;
            let labels: Vec<String> = text.split('.').map(punycode_label).collect();
            Some(labels.join(".").encode_utf16().collect())
        }
    }

    fn punycode_label(label: &str) -> String {
        let label = label.to_lowercase();
        if label.is_ascii() {
            return label;
        }
        let code_points: Vec<u32> = label.chars().map(u32::from).collect();
        format!("xn--{}", punycode_encode(&code_points))
    }

    /// Punycode of RFC 3492, with the parameters of its section 5.
    fn punycode_encode(input: &[u32]) -> String {
        const BASE: u32 = 36;
        const T_MIN: u32 = 1;
        const T_MAX: u32 = 26;
        const SKEW: u32 = 38;
        const DAMP: u32 = 700;
        const INITIAL_BIAS: u32 = 72;
        const INITIAL_N: u32 = 128;

        fn digit(d: u32) -> char {
            if d < 26 {
                char::from(b'a' + d as u8)
            } else {
                char::from(b'0' + (d - 26) as u8)
            }
        }
        fn adapt(delta: u32, points: u32, first: bool) -> u32 {
            let mut delta = if first { delta / DAMP } else { delta / 2 };
            delta += delta / points;
            let mut k = 0;
            while delta > ((BASE - T_MIN) * T_MAX) / 2 {
                delta /= BASE - T_MIN;
                k += BASE;
            }
            k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
        }

        let mut output: String = input
            .iter()
            .filter(|&&c| c < 0x80)
            .map(|&c| char::from_u32(c).unwrap_or('?'))
            .collect();
        let basic = output.len() as u32;
        if basic > 0 {
            output.push('-');
        }
        let mut n = INITIAL_N;
        let mut delta: u32 = 0;
        let mut bias = INITIAL_BIAS;
        let mut handled = basic;
        while (handled as usize) < input.len() {
            let m = input.iter().copied().filter(|&c| c >= n).min().unwrap_or(n);
            delta += (m - n) * (handled + 1);
            n = m;
            for &c in input {
                if c < n {
                    delta += 1;
                }
                if c == n {
                    let mut q = delta;
                    let mut k = BASE;
                    loop {
                        let t = if k <= bias {
                            T_MIN
                        } else if k >= bias + T_MAX {
                            T_MAX
                        } else {
                            k - bias
                        };
                        if q < t {
                            break;
                        }
                        output.push(digit(t + (q - t) % (BASE - t)));
                        q = (q - t) / (BASE - t);
                        k += BASE;
                    }
                    output.push(digit(q));
                    bias = adapt(delta, handled + 1, handled == basic);
                    delta = 0;
                    handled += 1;
                }
            }
            delta += 1;
            n += 1;
        }
        output
    }

    /// Parses an origin of a test. The non-ASCII ones go through the IDNA.
    fn origin_url(text: &str) -> GURL {
        if text.is_ascii() {
            gurl(text)
        } else {
            GURL::from_bytes(&Url::with_idna(&PunycodeIdna), text.as_bytes())
        }
    }

    /// MD5 as RFC 1321 defines it, for the tests only. The expected prefixes
    /// in the tests come from `md5sum` on the same inputs.
    fn reference_md5(message: &[u8]) -> [u8; 16] {
        const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
        let k: Vec<u32> = (0..64)
            .map(|i| (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32)
            .collect();

        let mut padded = message.to_vec();
        padded.push(0x80);
        while padded.len() % 64 != 56 {
            padded.push(0);
        }
        padded.extend_from_slice(&((message.len() as u64).wrapping_mul(8)).to_le_bytes());

        let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        for block in padded.chunks_exact(64) {
            let m: Vec<u32> = block
                .chunks_exact(4)
                .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
                .collect();
            let [mut a, mut b, mut c, mut d] = state;
            for i in 0..64 {
                let (f, g) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let rotated = a
                    .wrapping_add(f)
                    .wrapping_add(k[i])
                    .wrapping_add(m[g])
                    .rotate_left(SHIFTS[(i / 16) * 4 + i % 4]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(rotated);
            }
            state[0] = state[0].wrapping_add(a);
            state[1] = state[1].wrapping_add(b);
            state[2] = state[2].wrapping_add(c);
            state[3] = state[3].wrapping_add(d);
        }
        let mut digest = [0u8; 16];
        for (i, word) in state.iter().enumerate() {
            digest[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
        }
        digest
    }

    /// A fake of the network: canned responses that are delivered on the
    /// queue, and requests that wait until a response is added.
    struct FakeLoaderFactory {
        queue: TaskQueue,
        state: Rc<RefCell<FakeState>>,
    }

    #[derive(Default)]
    struct FakeState {
        /// The canned response of each URL: the status and the body.
        responses: BTreeMap<String, (u16, Vec<u8>)>,
        /// The requests that have no response yet, with their ids.
        pending: Vec<(u64, String, DownloadCallback)>,
        next_id: u64,
    }

    /// Cancels a pending request when dropped.
    struct PendingRequest {
        id: u64,
        state: Weak<RefCell<FakeState>>,
    }

    impl Drop for PendingRequest {
        fn drop(&mut self) {
            if let Some(state) = self.state.upgrade() {
                state
                    .borrow_mut()
                    .pending
                    .retain(|(id, _, _)| *id != self.id);
            }
        }
    }

    /// The completion of a response in the form that the downloader gives.
    fn complete_with(status: u16, body: &[u8]) -> (Option<Vec<u8>>, i32) {
        if status == HTTP_OK {
            (Some(body.to_vec()), OK)
        } else {
            // SimpleURLLoader gives no body for an HTTP error.
            (None, HTTP_FAILURE)
        }
    }

    impl FakeLoaderFactory {
        fn new(queue: TaskQueue) -> Self {
            Self {
                queue,
                state: Rc::new(RefCell::new(FakeState::default())),
            }
        }

        /// `AddResponse`: a request for `url` is answered. Requests that are
        /// already pending for it are answered now.
        fn add_response(&self, url: &str, body: &[u8], status: u16) {
            let ready: Vec<DownloadCallback> = {
                let mut state = self.state.borrow_mut();
                state
                    .responses
                    .insert(url.to_owned(), (status, body.to_vec()));
                let mut ready = Vec::new();
                let mut i = 0;
                while i < state.pending.len() {
                    if state.pending[i].1 == url {
                        let (_, _, callback) = state.pending.remove(i);
                        ready.push(callback);
                    } else {
                        i += 1;
                    }
                }
                ready
            };
            for callback in ready {
                let (body, net_error) = complete_with(status, body);
                self.queue.post(move || callback(body, net_error));
            }
        }

        /// `NumPending`: the requests that wait for a response.
        fn num_pending(&self) -> usize {
            self.state.borrow().pending.len()
        }

        /// `SimulateResponseForPendingRequest`: answers the first pending
        /// request for `url` now. Returns false when there is none.
        fn simulate_response_for_pending_request(
            &self,
            url: &str,
            body: &[u8],
            status: u16,
        ) -> bool {
            let callback = {
                let mut state = self.state.borrow_mut();
                let Some(index) = state.pending.iter().position(|(_, u, _)| u == url) else {
                    return false;
                };
                state.pending.remove(index).2
            };
            let (body, net_error) = complete_with(status, body);
            callback(body, net_error);
            true
        }
    }

    impl SpecDownloader for FakeLoaderFactory {
        fn download_to_string_of_unbounded_size(
            &self,
            url: &GURL,
            on_complete: DownloadCallback,
        ) -> DownloadHandle {
            let url_text = String::from_utf8_lossy(url.spec()).into_owned();
            let response = self.state.borrow().responses.get(&url_text).cloned();
            if let Some((status, body)) = response {
                let (body, net_error) = complete_with(status, &body);
                self.queue.post(move || on_complete(body, net_error));
                return Box::new(());
            }
            let id = {
                let mut state = self.state.borrow_mut();
                let id = state.next_id;
                state.next_id += 1;
                state.pending.push((id, url_text, on_complete));
                id
            };
            Box::new(PendingRequest {
                id,
                state: Rc::downgrade(&self.state),
            })
        }
    }

    /// Serializes a shard that has the given minimum lengths per host.
    fn serialized_shard(entries: &[(&str, u32)]) -> Vec<u8> {
        let mut shard = PasswordRequirementsShard::default();
        for (host, min_length) in entries {
            shard
                .specs
                .entry((*host).to_owned())
                .or_default()
                .min_length = Some(*min_length);
        }
        shard.encode()
    }

    fn min_length_of(spec: &PasswordRequirementsSpec) -> Option<u32> {
        spec.min_length
    }

    fn spec_with_min_length(min_length: u32) -> PasswordRequirementsSpec {
        PasswordRequirementsSpec {
            min_length: Some(min_length),
            ..PasswordRequirementsSpec::default()
        }
    }

    #[test]
    fn fetch_data() {
        // An empty spec is returned for all error cases (time outs, server
        // responding with anything but HTTP_OK).
        let empty_spec = PasswordRequirementsSpec::default();
        let success_spec_for_example_com = spec_with_min_length(17);
        // The C++ test sets 18 and then overwrites it with 19 for this spec.
        let success_spec_for_m_example_com = spec_with_min_length(19);
        let success_spec_for_uber_example_com = spec_with_min_length(20);

        // The shard has the entries of the C++ test. The IP entry is stored in
        // the buffer, empty, and is not expected to be processed. The punycoded
        // entry is used for an origin with a non-ASCII host.
        let mut shard = PasswordRequirementsShard::default();
        shard
            .specs
            .insert("example.com".to_owned(), spec_with_min_length(17));
        shard
            .specs
            .insert("m.example.com".to_owned(), spec_with_min_length(19));
        shard.specs.insert(
            "192.168.1.1".to_owned(),
            PasswordRequirementsSpec::default(),
        );
        shard.specs.insert(
            "xn--ber-example-shb.com".to_owned(),
            spec_with_min_length(20),
        );
        let serialized_shard = shard.encode();

        // If this magic timeout value is set, simulate a timeout.
        const MAGIC_TIMEOUT: i32 = 10;

        struct Case {
            test_name: &'static str,
            origin: &'static str,
            generation: i32,
            prefix_length: usize,
            timeout: i32,
            requested_url: &'static str,
            response_content: Vec<u8>,
            response_status: u16,
            expected_spec: PasswordRequirementsSpec,
            expected_result: ResultCode,
        }

        let cases = vec![
            Case {
                test_name: "Business as usual",
                origin: "https://www.example.com",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                // See echo -n example.com | md5sum | cut -b 1-4
                requested_url: "5aba",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "Parts before the eTLD+1 don't matter",
                // m.example.com instead of www.example.com creates the same
                // hash prefix.
                origin: "https://m.example.com",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                requested_url: "5aba",
                response_content: serialized_shard.clone(),
                // But the shard contains a special entry for m.example.com, so
                // the more specific element is returned.
                response_status: HTTP_OK,
                expected_spec: success_spec_for_m_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "The generation is encoded in the url",
                origin: "https://www.example.com",
                // Here the test differs from the default:
                generation: 2,
                prefix_length: 32,
                timeout: 1000,
                requested_url: "5aba",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "Shorter prefixes are reflected in the URL",
                origin: "https://m.example.com",
                generation: 1,
                // The prefix "5abc" starts with 0b01011010. If the prefix is
                // limited to the first 3 bits, b0100 = 0x4 remains and the rest
                // is zeroed out.
                prefix_length: 3,
                timeout: 1000,
                requested_url: "4000",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_m_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "Simulate a 404 response",
                origin: "https://www.example.com",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                requested_url: "5aba",
                response_content: b"Not found".to_vec(),
                // If a file is not found on the server, the spec should be
                // empty.
                response_status: HTTP_NOT_FOUND,
                expected_spec: empty_spec.clone(),
                expected_result: ResultCode::ErrorFailedToFetch,
            },
            Case {
                test_name: "Simulate a timeout",
                origin: "https://www.example.com",
                generation: 1,
                prefix_length: 32,
                // This simulates a timeout.
                timeout: MAGIC_TIMEOUT,
                // This makes sure that the server does not respond by itself:
                // the request is for another URL than the canned response.
                requested_url: "dont_respond",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: empty_spec.clone(),
                expected_result: ResultCode::ErrorTimeout,
            },
            Case {
                test_name: "Zero prefix",
                origin: "https://www.example.com",
                generation: 1,
                // A zero prefix will be the hard-coded Finch default and should
                // work.
                prefix_length: 0,
                timeout: 1000,
                requested_url: "0000",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "IP addresses give the empty spec",
                origin: "http://192.168.1.1/",
                generation: 0,
                // No network request is sent for an IP address.
                prefix_length: 0,
                timeout: 1000,
                requested_url: "0000",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: empty_spec.clone(),
                expected_result: ResultCode::ErrorInvalidOrigin,
            },
            Case {
                test_name: "chrome:// scheme gives the empty spec",
                origin: "chrome://settings",
                generation: 0,
                prefix_length: 0,
                timeout: 1000,
                requested_url: "0000",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: empty_spec.clone(),
                expected_result: ResultCode::ErrorInvalidOrigin,
            },
            Case {
                test_name: "Trailing period is normalized",
                // Despite the trailing '.', everything is like for example.com
                origin: "https://www.example.com.",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                requested_url: "5aba",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "Test punycoding",
                origin: "https://www.über-example.com",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                // See echo -n xn--ber-example-shb.com | md5sum | cut -b 1-4
                requested_url: "e5db",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: success_spec_for_uber_example_com.clone(),
                expected_result: ResultCode::FoundSpec,
            },
            Case {
                test_name: "Test no entry",
                origin: "https://www.no-entry.com",
                generation: 1,
                prefix_length: 32,
                timeout: 1000,
                // See echo -n no-entry.com | md5sum | cut -b 1-4
                requested_url: "7579",
                response_content: serialized_shard.clone(),
                response_status: HTTP_OK,
                expected_spec: empty_spec.clone(),
                expected_result: ResultCode::FoundNoSpec,
            },
        ];

        for case in cases {
            let queue = TaskQueue::default();
            let loader = Rc::new(FakeLoaderFactory::new(queue.clone()));
            // The canned response is registered for the URL of the request. In
            // the timeout case it is for a URL that is never requested.
            let full_url = format!("{SERVER_URL}{}/{}", case.generation, case.requested_url);
            loader.add_response(&full_url, &case.response_content, case.response_status);

            // Data to be collected from the callback.
            let callback_called = Rc::new(Cell::new(false));
            let returned_spec = Rc::new(RefCell::new(PasswordRequirementsSpec::default()));

            // Trigger the network request and record data of the callback.
            let mut fetcher = PasswordRequirementsSpecFetcherImpl::new(
                Some(loader.clone()),
                Rc::new(ReferenceMd5Primitives),
                test_graph(),
                queue.clone(),
                case.generation,
                case.prefix_length,
                case.timeout,
            );
            let called = callback_called.clone();
            let spec_out = returned_spec.clone();
            fetcher.fetch(
                &origin_url(case.origin),
                Box::new(move |spec: &PasswordRequirementsSpec| {
                    called.set(true);
                    *spec_out.borrow_mut() = spec.clone();
                }),
            );
            queue.run_until_idle();
            if case.timeout == MAGIC_TIMEOUT {
                // Make sure that the request takes longer than the timeout and
                // gets killed by the timer.
                queue.fast_forward_by(TimeDelta::from_millis(2 * i64::from(MAGIC_TIMEOUT)));
                queue.run_until_idle();
            }
            assert!(callback_called.get(), "{}", case.test_name);
            assert_eq!(
                case.expected_spec.encode(),
                returned_spec.borrow().encode(),
                "{}",
                case.test_name
            );
            let _ = case.expected_result;
        }
    }

    /// Two requests for the same shard before the network answered send only
    /// one network request.
    #[test]
    fn fetch_data_interleaved() {
        for simulate_timeout in [false, true] {
            // Set up the data that will be served.
            let serialized = serialized_shard(&[("a.com", 17), ("b.com", 18)]);

            let queue = TaskQueue::default();
            let loader = Rc::new(FakeLoaderFactory::new(queue.clone()));

            // Target into which data will be written by the callback. Set some
            // values to see whether they get overridden by the callback.
            let spec_for_a = Rc::new(RefCell::new(spec_with_min_length(1)));
            let spec_for_b = Rc::new(RefCell::new(spec_with_min_length(1)));

            // With a prefix length of 0, only one shard exists, so the requests
            // go to the same endpoint and are unified into one network request.
            let version = 1;
            let prefix_length = 0;
            let timeout = 1000;
            let mut fetcher = PasswordRequirementsSpecFetcherImpl::new(
                Some(loader.clone()),
                Rc::new(ReferenceMd5Primitives),
                test_graph(),
                queue.clone(),
                version,
                prefix_length,
                timeout,
            );
            let out_a = spec_for_a.clone();
            fetcher.fetch(
                &gurl("http://a.com"),
                Box::new(move |spec: &PasswordRequirementsSpec| {
                    *out_a.borrow_mut() = spec.clone();
                }),
            );
            let out_b = spec_for_b.clone();
            fetcher.fetch(
                &gurl("http://b.com"),
                Box::new(move |spec: &PasswordRequirementsSpec| {
                    *out_b.borrow_mut() = spec.clone();
                }),
            );
            assert_eq!(1, loader.num_pending());

            if simulate_timeout {
                queue.fast_forward_by(TimeDelta::from_millis(2 * i64::from(timeout)));
                queue.run_until_idle();
                assert_eq!(None, min_length_of(&spec_for_a.borrow()));
                assert_eq!(None, min_length_of(&spec_for_b.borrow()));
            } else {
                loader.add_response(&format!("{SERVER_URL}1/0000"), &serialized, HTTP_OK);
                queue.run_until_idle();
                assert_eq!(Some(17), min_length_of(&spec_for_a.borrow()));
                assert_eq!(Some(18), min_length_of(&spec_for_b.borrow()));
            }
        }
    }

    /// In incognito mode there is no URL loader factory. The fetcher returns an
    /// empty spec in that case.
    #[test]
    fn fetch_data_without_url_loader_factory() {
        let queue = TaskQueue::default();

        // Target into which data will be written by the callback. Set some
        // values to see whether they get overridden by the callback.
        let received_spec = Rc::new(RefCell::new(spec_with_min_length(1)));

        let version = 1;
        let prefix_length = 0;
        let timeout = 1000;
        let mut fetcher = PasswordRequirementsSpecFetcherImpl::new(
            None,
            Rc::new(ReferenceMd5Primitives),
            test_graph(),
            queue.clone(),
            version,
            prefix_length,
            timeout,
        );
        let out = received_spec.clone();
        fetcher.fetch(
            &gurl("http://a.com"),
            Box::new(move |spec: &PasswordRequirementsSpec| {
                *out.borrow_mut() = spec.clone();
            }),
        );
        queue.run_until_idle();
        assert_eq!(None, min_length_of(&received_spec.borrow()));
    }

    /// The fetcher the callbacks reach, in a cell so that a callback can
    /// destroy it.
    type SharedFetcher = Rc<RefCell<Option<PasswordRequirementsSpecFetcherImpl>>>;

    /// Two origins share one lookup. The first callback destroys the fetcher,
    /// and the second callback must not run.
    fn fetch_two_batched(
        queue: &TaskQueue,
        loader: &Rc<FakeLoaderFactory>,
        second_called: &Rc<Cell<bool>>,
    ) -> SharedFetcher {
        let fetcher: SharedFetcher = Rc::new(RefCell::new(Some(
            PasswordRequirementsSpecFetcherImpl::new(
                Some(loader.clone()),
                Rc::new(ReferenceMd5Primitives),
                test_graph(),
                queue.clone(),
                1,
                0,
                1000,
            ),
        )));
        let destroy = fetcher.clone();
        fetcher.borrow_mut().as_mut().unwrap().fetch(
            &gurl("http://a.com"),
            Box::new(move |_spec: &PasswordRequirementsSpec| {
                destroy.borrow_mut().take();
            }),
        );
        let called = second_called.clone();
        fetcher.borrow_mut().as_mut().unwrap().fetch(
            &gurl("http://b.com"),
            Box::new(move |_spec: &PasswordRequirementsSpec| {
                called.set(true);
            }),
        );
        fetcher
    }

    #[test]
    fn stop_dispatching_batched_callbacks_when_destroyed_on_complete() {
        let queue = TaskQueue::default();
        let loader = Rc::new(FakeLoaderFactory::new(queue.clone()));
        let second_callback_called = Rc::new(Cell::new(false));
        let fetcher = fetch_two_batched(&queue, &loader, &second_callback_called);

        assert_eq!(1, loader.num_pending());
        let shard = serialized_shard(&[("a.com", 17), ("b.com", 18)]);
        assert!(loader.simulate_response_for_pending_request(
            &format!("{SERVER_URL}1/0000"),
            &shard,
            HTTP_OK
        ));
        assert!(fetcher.borrow().is_none());
        assert!(!second_callback_called.get());
    }

    #[test]
    fn stop_dispatching_batched_callbacks_when_destroyed_on_error() {
        let queue = TaskQueue::default();
        let loader = Rc::new(FakeLoaderFactory::new(queue.clone()));
        let second_callback_called = Rc::new(Cell::new(false));
        let fetcher = fetch_two_batched(&queue, &loader, &second_callback_called);

        assert_eq!(1, loader.num_pending());
        assert!(loader.simulate_response_for_pending_request(
            &format!("{SERVER_URL}1/0000"),
            b"",
            HTTP_NOT_FOUND
        ));
        assert!(fetcher.borrow().is_none());
        assert!(!second_callback_called.get());
    }

    #[test]
    fn stop_dispatching_batched_callbacks_when_destroyed_on_timeout() {
        let queue = TaskQueue::default();
        let loader = Rc::new(FakeLoaderFactory::new(queue.clone()));
        let second_callback_called = Rc::new(Cell::new(false));
        let fetcher = fetch_two_batched(&queue, &loader, &second_callback_called);

        assert_eq!(1, loader.num_pending());
        queue.fast_forward_by(TimeDelta::from_millis(1000));
        assert!(fetcher.borrow().is_none());
        assert!(!second_callback_called.get());
    }
}
