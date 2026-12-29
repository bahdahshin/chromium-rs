// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_requirements_service.h`
//! and `.cc`.
//!
//! The C++ `base::WeakPtr` of the service is replaced by a shared cache: the
//! caches live in an `Rc<RefCell<..>>`, and the fetcher callbacks keep a `Weak`
//! to it. When the service is dropped, the callbacks that are still pending do
//! nothing, as the C++ invalidated weak pointers do. The caches are borrowed
//! only while they are read or written, never while a user callback runs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::strings::string_to_int;
use chromium_base::task::TaskQueue;
use chromium_proto::components::autofill::core::browser::proto::password_requirements::PasswordRequirementsSpec;
use components_autofill_s8::signatures::{FieldSignature, FormSignature};
use components_password_manager_s1::common::password_manager_features::{
    GENERATION_REQUIREMENTS_PREFIX_LENGTH, GENERATION_REQUIREMENTS_TIMEOUT,
    GENERATION_REQUIREMENTS_VERSION,
};
use components_password_manager_s2::browser::generation::password_requirements_spec_fetcher::PasswordRequirementsSpecFetcher;
use components_password_manager_s4::browser::generation::password_generator::sanitize_requirements_spec;
use components_password_manager_s9::password_requirements_spec_fetcher_impl::{
    PasswordRequirementsSpecFetcherImpl, SpecDownloader,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use net_base_s1::registry_controlled_domain::SuffixSet;
use url_s2::gurl::GURL;

use crate::lru_cache::LruCache;

/// `FetchPasswordRequirementsSpecCallback`: receives the spec, once.
pub type FetchPasswordRequirementsSpecCallback = Box<dyn FnOnce(PasswordRequirementsSpec)>;

/// `kCacheSizeForDomainKeyedSpecs`.
const CACHE_SIZE_FOR_DOMAIN_KEYED_SPECS: usize = 200;
/// `kCacheSizeForSignatureKeyedSpecs`.
const CACHE_SIZE_FOR_SIGNATURE_KEYED_SPECS: usize = 500;

/// The two MRU caches of the service. Their keys are the spec of the GURL
/// (`GURL::operator<` compares the spec) and the pair of signatures.
struct Caches {
    specs_for_domains: LruCache<Vec<u8>, PasswordRequirementsSpec>,
    specs_for_signatures: LruCache<(FormSignature, FieldSignature), PasswordRequirementsSpec>,
}

impl Caches {
    /// `OnFetchedRequirements`: stores the sanitized spec for the domain.
    fn on_fetched_requirements(
        &mut self,
        main_frame_domain: &GURL,
        spec: &PasswordRequirementsSpec,
    ) {
        self.specs_for_domains.put(
            domain_key(main_frame_domain),
            sanitize_requirements_spec(spec),
        );
    }
}

/// The key of `specs_for_domains_` for `main_frame_domain`.
fn domain_key(main_frame_domain: &GURL) -> Vec<u8> {
    main_frame_domain.spec().to_vec()
}

/// Caches the password requirements of domains and of fields, and fetches
/// them. Port of `password_manager::PasswordRequirementsService`.
pub struct PasswordRequirementsService {
    caches: Rc<RefCell<Caches>>,
    /// `fetcher_`. `None` means that no network requests happen.
    fetcher: Option<Box<dyn PasswordRequirementsSpecFetcher>>,
}

impl PasswordRequirementsService {
    /// The constructor. If `fetcher` is `None`, no network requests happen.
    pub fn new(fetcher: Option<Box<dyn PasswordRequirementsSpecFetcher>>) -> Self {
        Self {
            caches: Rc::new(RefCell::new(Caches {
                specs_for_domains: LruCache::new(CACHE_SIZE_FOR_DOMAIN_KEYED_SPECS),
                specs_for_signatures: LruCache::new(CACHE_SIZE_FOR_SIGNATURE_KEYED_SPECS),
            })),
            fetcher,
        }
    }

    /// `GetSpec`. Returns the password requirements for a field that appears on
    /// a site with domain `main_frame_domain` and has the specified
    /// `form_signature` and `field_signature`. Returns only results that were
    /// added with [`Self::add_spec`] or [`Self::prefetch_spec`] and are still in
    /// the cache.
    pub fn get_spec(
        &mut self,
        main_frame_domain: &GURL,
        form_signature: FormSignature,
        field_signature: FieldSignature,
    ) -> PasswordRequirementsSpec {
        let mut caches = self.caches.borrow_mut();
        let mut result = PasswordRequirementsSpec::default();

        let by_signature = caches
            .specs_for_signatures
            .get(&(form_signature, field_signature))
            .map(|spec| spec.clone());
        let found_item_by_signature = by_signature.is_some();
        if let Some(spec) = by_signature {
            result = spec;
        }

        if let Some(spec) = caches.specs_for_domains.get(&domain_key(main_frame_domain)) {
            if !found_item_by_signature {
                // If nothing was found by signature, `spec` can be adopted.
                result = spec.clone();
            } else if spec.has_priority()
                && (!result.has_priority() || spec.priority() > result.priority())
            {
                // If something was found by signature, override with `spec` only
                // in case the priority of `spec` exceeds the priority of the data
                // found by signature.
                result = spec.clone();
            }
        }
        result
    }

    /// `PrefetchSpec`. Triggers a fetch for password requirements for the
    /// domain `main_frame_domain` and stores them in the MRU cache.
    pub fn prefetch_spec(&mut self, main_frame_domain: &GURL) {
        let Some(fetcher) = self.fetcher.as_mut() else {
            return;
        };

        // No need to fetch the same data multiple times.
        let already_cached = self
            .caches
            .borrow_mut()
            .specs_for_domains
            .get(&domain_key(main_frame_domain))
            .is_some();
        if already_cached {
            return;
        }

        let weak = Rc::downgrade(&self.caches);
        let domain = main_frame_domain.clone();
        fetcher.fetch(
            main_frame_domain,
            Box::new(move |spec: &PasswordRequirementsSpec| {
                if let Some(caches) = weak.upgrade() {
                    caches.borrow_mut().on_fetched_requirements(&domain, spec);
                }
            }),
        );
    }

    /// `AddSpec`. Stores the password requirements for `main_frame_domain` and
    /// for the field identified by `form_signature` and `field_signature` in the
    /// MRU caches. The domain entry is replaced only if its priority is not
    /// higher.
    pub fn add_spec(
        &mut self,
        main_frame_domain: &GURL,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        spec: &PasswordRequirementsSpec,
    ) {
        let sanitized_spec = sanitize_requirements_spec(spec);
        let mut caches = self.caches.borrow_mut();
        caches
            .specs_for_signatures
            .put((form_signature, field_signature), sanitized_spec.clone());

        let key = domain_key(main_frame_domain);
        if let Some(existing_spec) = caches.specs_for_domains.get(&key) {
            if existing_spec.priority() > sanitized_spec.priority() {
                return;
            }
        }
        caches.specs_for_domains.put(key, sanitized_spec);
    }

    /// `FetchPasswordRequirementsSpec`. Retrieves the spec for a domain
    /// asynchronously. The callback runs before this function returns if the
    /// spec is cached, or if the domain is invalid or there is no fetcher.
    pub fn fetch_password_requirements_spec(
        &mut self,
        main_frame_domain: &GURL,
        callback: FetchPasswordRequirementsSpecCallback,
    ) {
        if !main_frame_domain.is_valid() {
            callback(PasswordRequirementsSpec::default());
            return;
        }

        let key = domain_key(main_frame_domain);
        let cached = self
            .caches
            .borrow_mut()
            .specs_for_domains
            .get(&key)
            .map(|spec| spec.clone());
        if let Some(spec) = cached {
            callback(spec);
            return;
        }

        if let Some(fetcher) = self.fetcher.as_mut() {
            let weak = Rc::downgrade(&self.caches);
            fetcher.fetch(
                main_frame_domain,
                Box::new(move |spec: &PasswordRequirementsSpec| {
                    // `HandlePasswordRequirementsSpecFetched`. Without the
                    // service, the callback is never run.
                    let Some(caches) = weak.upgrade() else {
                        return;
                    };
                    let sanitized_spec = sanitize_requirements_spec(spec);
                    caches
                        .borrow_mut()
                        .specs_for_domains
                        .put(key, sanitized_spec.clone());
                    callback(sanitized_spec);
                }),
            );
            return;
        }

        callback(PasswordRequirementsSpec::default());
    }

    /// `ClearDataForTesting`: wipes the MRU cached data so that it gets fetched
    /// again. The C++ method is compiled only for unit tests.
    pub fn clear_data_for_testing(&mut self) {
        self.clear_data_for_testing_impl();
    }

    /// `ClearDataForTestingImpl`.
    fn clear_data_for_testing_impl(&mut self) {
        let mut caches = self.caches.borrow_mut();
        caches.specs_for_domains.clear();
        caches.specs_for_signatures.clear();
    }
}

/// `CreatePasswordRequirementsService`: the service with the real fetcher.
///
/// The C++ function takes a `SharedURLLoaderFactory`. Here the caller gives the
/// `SpecDownloader` that makes the network request (`None` if there is none),
/// the hash primitives, the public suffix list, the task queue for the
/// timeouts, and the parameters of the field trial
/// `GENERATION_REQUIREMENTS_FIELD_TRIAL`. Keys that are missing or not numbers
/// keep their defaults: version 1, prefix length 0 and timeout 5000 ms.
pub fn create_password_requirements_service(
    url_loader: Option<Rc<dyn SpecDownloader>>,
    primitives: Rc<dyn ObsoletePrimitives>,
    graph: Rc<dyn SuffixSet>,
    queue: TaskQueue,
    field_trial_params: &BTreeMap<String, String>,
) -> PasswordRequirementsService {
    // Default parameters.
    let mut version: i32 = 1;
    let mut prefix_length: i32 = 0;
    let mut timeout_in_ms: i32 = 5000;

    // Override defaults with parameters from field trial if defined.
    let parse = |key: &str| {
        string_to_int::<i32>(
            field_trial_params
                .get(key)
                .map(String::as_str)
                .unwrap_or(""),
        )
    };
    if let Some(value) = parse(GENERATION_REQUIREMENTS_VERSION) {
        version = value;
    }
    if let Some(value) = parse(GENERATION_REQUIREMENTS_PREFIX_LENGTH) {
        prefix_length = value;
    }
    if let Some(value) = parse(GENERATION_REQUIREMENTS_TIMEOUT) {
        timeout_in_ms = value;
    }

    // The C++ passes `int prefix_length` to a `size_t` parameter, so a negative
    // value becomes a very large number, as it does here.
    let fetcher = PasswordRequirementsSpecFetcherImpl::new(
        url_loader,
        primitives,
        graph,
        queue,
        version,
        prefix_length as usize,
        timeout_in_ms,
    );
    PasswordRequirementsService::new(Some(Box::new(fetcher)))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_proto::components::autofill::core::browser::proto::password_requirements::PasswordRequirementsSpec_CharacterClass;
    use chromium_proto::components::autofill::core::browser::proto::password_requirements_shard::PasswordRequirementsShard;
    use chromium_proto::wire::Message;
    use components_password_manager_s2::browser::generation::password_requirements_spec_fetcher::FetchCallback;
    use components_password_manager_s9::password_requirements_spec_fetcher_impl::{
        DownloadCallback, DownloadHandle,
    };
    use crypto_s1::primitives::{HashState, HmacState};
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::net_error_list::OK;
    use url_parse_s1::gurl;

    use super::*;

    /// The fake fetcher of the test: it returns the data that is set for an
    /// origin, or an empty spec, and counts the fetches.
    #[derive(Default)]
    struct MockState {
        data_to_return: BTreeMap<Vec<u8>, PasswordRequirementsSpec>,
        fetch_count: BTreeMap<Vec<u8>, i32>,
    }

    struct MockFetcher {
        state: Rc<RefCell<MockState>>,
    }

    impl PasswordRequirementsSpecFetcher for MockFetcher {
        fn fetch(&mut self, origin: &GURL, callback: FetchCallback) {
            let key = domain_key(origin);
            let spec = {
                let mut state = self.state.borrow_mut();
                *state.fetch_count.entry(key.clone()).or_insert(0) += 1;
                state.data_to_return.get(&key).cloned().unwrap_or_default()
            };
            callback(&spec);
        }
    }

    /// The `PasswordRequirementsServiceTest` fixture: the service with the
    /// mock fetcher, the origin and the signatures.
    struct Fixture {
        origin: GURL,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        fetcher_state: Rc<RefCell<MockState>>,
        service: PasswordRequirementsService,
    }

    impl Fixture {
        fn new() -> Self {
            let fetcher_state = Rc::new(RefCell::new(MockState::default()));
            let fetcher = MockFetcher {
                state: fetcher_state.clone(),
            };
            Self {
                origin: gurl("http://www.example.com/"),
                form_signature: FormSignature::new(123),
                field_signature: FieldSignature::new(22),
                fetcher_state,
                service: PasswordRequirementsService::new(Some(Box::new(fetcher))),
            }
        }

        fn set_data_to_return(&self, origin: &GURL, spec: &PasswordRequirementsSpec) {
            self.fetcher_state
                .borrow_mut()
                .data_to_return
                .insert(domain_key(origin), spec.clone());
        }

        fn get_fetch_count(&self, origin: &GURL) -> i32 {
            self.fetcher_state
                .borrow()
                .fetch_count
                .get(&domain_key(origin))
                .copied()
                .unwrap_or(0)
        }
    }

    /// A callback that stores the spec it receives, like `TestFuture`.
    fn future() -> (
        Rc<RefCell<Option<PasswordRequirementsSpec>>>,
        FetchPasswordRequirementsSpecCallback,
    ) {
        let slot = Rc::new(RefCell::new(None));
        let writer = slot.clone();
        (
            slot,
            Box::new(move |spec| {
                *writer.borrow_mut() = Some(spec);
            }),
        )
    }

    fn spec_with_max_length(max_length: u32) -> PasswordRequirementsSpec {
        PasswordRequirementsSpec {
            max_length: Some(max_length),
            ..PasswordRequirementsSpec::default()
        }
    }

    fn spec_with_max_length_and_priority(
        max_length: u32,
        priority: u32,
    ) -> PasswordRequirementsSpec {
        PasswordRequirementsSpec {
            max_length: Some(max_length),
            priority: Some(priority),
            ..PasswordRequirementsSpec::default()
        }
    }

    #[test]
    fn exercise_everything() {
        // The names follow the C++ test: spec_l${max_length}_p${priority}, where
        // 0 means that no value is specified.
        let spec_l0_p0 = PasswordRequirementsSpec::default();
        let spec_l9_p0 = spec_with_max_length(9);
        let spec_l11_p10 = spec_with_max_length_and_priority(11, 10);
        let spec_l12_p20 = spec_with_max_length_and_priority(12, 20);
        let spec_l15_p30 = spec_with_max_length_and_priority(15, 30);

        struct Case {
            test_name: &'static str,
            spec_for_signature: Option<PasswordRequirementsSpec>,
            spec_for_domain: Option<PasswordRequirementsSpec>,
            expected: PasswordRequirementsSpec,
        }
        let tests = [
            Case {
                test_name: "No data prefechted",
                spec_for_signature: None,
                spec_for_domain: None,
                expected: spec_l0_p0,
            },
            Case {
                test_name: "Only domain wide spec",
                spec_for_signature: None,
                spec_for_domain: Some(spec_l9_p0.clone()),
                expected: spec_l9_p0.clone(),
            },
            Case {
                test_name: "Only signature based spec",
                spec_for_signature: Some(spec_l9_p0.clone()),
                spec_for_domain: None,
                expected: spec_l9_p0.clone(),
            },
            Case {
                test_name: "Domain spec can override spec based on signature",
                spec_for_signature: Some(spec_l11_p10.clone()),
                spec_for_domain: Some(spec_l12_p20.clone()),
                expected: spec_l12_p20.clone(),
            },
            Case {
                test_name: "Signature spec can override spec based on domain",
                spec_for_signature: Some(spec_l15_p30.clone()),
                spec_for_domain: Some(spec_l12_p20.clone()),
                expected: spec_l15_p30.clone(),
            },
            Case {
                test_name: "Dealing with unset priority in domain",
                spec_for_signature: Some(spec_l11_p10.clone()),
                spec_for_domain: Some(spec_l9_p0.clone()),
                expected: spec_l11_p10.clone(),
            },
            Case {
                test_name: "Dealing with unset priority in signature",
                spec_for_signature: Some(spec_l9_p0.clone()),
                spec_for_domain: Some(spec_l11_p10.clone()),
                expected: spec_l11_p10.clone(),
            },
        ];

        let mut fixture = Fixture::new();
        for test in tests {
            fixture.service.clear_data_for_testing();
            if let Some(spec) = &test.spec_for_domain {
                let origin = fixture.origin.clone();
                fixture.set_data_to_return(&origin, spec);
                fixture.service.prefetch_spec(&origin);
            }
            if let Some(spec) = &test.spec_for_signature {
                let origin = fixture.origin.clone();
                fixture.service.add_spec(
                    &origin,
                    fixture.form_signature,
                    fixture.field_signature,
                    spec,
                );
            }

            let result = fixture.service.get_spec(
                &fixture.origin,
                fixture.form_signature,
                fixture.field_signature,
            );

            assert_eq!(
                test.expected.has_priority(),
                result.has_priority(),
                "{}",
                test.test_name
            );
            assert_eq!(
                test.expected.priority(),
                result.priority(),
                "{}",
                test.test_name
            );
            assert_eq!(
                test.expected.has_max_length(),
                result.has_max_length(),
                "{}",
                test.test_name
            );
            if test.expected.has_max_length() {
                assert_eq!(
                    test.expected.max_length(),
                    result.max_length(),
                    "{}",
                    test.test_name
                );
            }
        }
    }

    #[test]
    fn fetch_password_requirements_spec_caching() {
        let mut fixture = Fixture::new();
        // Initially, no fetch should have been called.
        assert_eq!(fixture.get_fetch_count(&fixture.origin), 0);

        let (first, first_callback) = future();
        fixture
            .service
            .fetch_password_requirements_spec(&fixture.origin, first_callback);
        assert!(first.borrow().is_some());
        // Checks that password requirement was fetched once.
        assert_eq!(fixture.get_fetch_count(&fixture.origin), 1);

        let (second, second_callback) = future();
        fixture
            .service
            .fetch_password_requirements_spec(&fixture.origin, second_callback);
        assert!(second.borrow().is_some());
        // The server was not asked again: the origin is in `specs_for_domains`.
        assert_eq!(fixture.get_fetch_count(&fixture.origin), 1);
    }

    #[test]
    fn fetch_with_empty_domain() {
        let mut fixture = Fixture::new();
        let empty_domain = GURL::default();
        assert!(!empty_domain.is_valid());
        // Initially, no fetch should have been called.
        assert_eq!(fixture.get_fetch_count(&empty_domain), 0);

        let (received, callback) = future();
        fixture
            .service
            .fetch_password_requirements_spec(&empty_domain, callback);

        // The fetcher should not be called.
        assert_eq!(fixture.get_fetch_count(&empty_domain), 0);
        // The callback should receive an empty spec.
        let spec = received.borrow().clone().expect("the callback ran");
        assert!(!spec.has_min_length());
        assert!(!spec.has_max_length());
        assert!(!spec.has_priority());
        fixture.service.clear_data_for_testing();
    }

    #[test]
    fn sanitize_malicious_specs() {
        let malicious_spec_lower = PasswordRequirementsSpec {
            lower_case: Some(character_class(Some("abc"), None)),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        let malicious_spec_upper = PasswordRequirementsSpec {
            upper_case: Some(character_class(Some("ABC"), None)),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        let malicious_spec_alphabetic = PasswordRequirementsSpec {
            alphabetic: Some(character_class(Some("abcABC"), None)),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        let malicious_spec_numeric = PasswordRequirementsSpec {
            numeric: Some(character_class(Some("123"), None)),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        // Less than kMinimumPasswordLength.
        let malicious_spec_short = PasswordRequirementsSpec {
            max_length: Some(3),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        let malicious_spec_symbols_alphanumeric = PasswordRequirementsSpec {
            symbols: Some(character_class(Some("!@#a"), None)),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };
        let malicious_spec_no_alphanumeric = PasswordRequirementsSpec {
            lower_case: Some(character_class(None, Some(0))),
            upper_case: Some(character_class(None, Some(0))),
            numeric: Some(character_class(None, Some(0))),
            priority: Some(100),
            ..PasswordRequirementsSpec::default()
        };

        let tests = [
            ("Lower case override", &malicious_spec_lower),
            ("Upper case override", &malicious_spec_upper),
            ("Alphabetic override", &malicious_spec_alphabetic),
            ("Numeric override", &malicious_spec_numeric),
            ("Too short max length", &malicious_spec_short),
            (
                "Symbols contain non-symbol",
                &malicious_spec_symbols_alphanumeric,
            ),
            ("No alphanumeric allowed", &malicious_spec_no_alphanumeric),
        ];

        let mut fixture = Fixture::new();
        for (test_name, malicious_spec) in tests {
            fixture.service.clear_data_for_testing();
            // Add via PrefetchSpec (which uses OnFetchedRequirements).
            let origin = fixture.origin.clone();
            fixture.set_data_to_return(&origin, malicious_spec);
            fixture.service.prefetch_spec(&origin);
            let result_prefetch =
                fixture
                    .service
                    .get_spec(&origin, fixture.form_signature, fixture.field_signature);
            assert!(!result_prefetch.has_priority(), "{test_name}");
            assert!(!result_prefetch.has_lower_case(), "{test_name}");
            assert!(!result_prefetch.has_max_length(), "{test_name}");

            fixture.service.clear_data_for_testing();
            // Add via AddSpec.
            fixture.service.add_spec(
                &origin,
                fixture.form_signature,
                fixture.field_signature,
                malicious_spec,
            );
            let result_add =
                fixture
                    .service
                    .get_spec(&origin, fixture.form_signature, fixture.field_signature);
            assert!(!result_add.has_priority(), "{test_name}");
            assert!(!result_add.has_lower_case(), "{test_name}");
            assert!(!result_add.has_max_length(), "{test_name}");
        }
    }

    fn character_class(
        character_set: Option<&str>,
        max: Option<u32>,
    ) -> PasswordRequirementsSpec_CharacterClass {
        PasswordRequirementsSpec_CharacterClass {
            character_set: character_set.map(str::to_owned),
            max,
            ..PasswordRequirementsSpec_CharacterClass::default()
        }
    }

    /// The MD5 of the test, as a test-only reference (RFC 1321). It is used only
    /// for the file name of the batched requests, which has no bits of the
    /// digest when the prefix length is 0.
    fn reference_md5(message: &[u8]) -> [u8; 16] {
        const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
        let constants: Vec<u32> = (0..64)
            .map(|i| (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32)
            .collect();
        let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        let mut data = message.to_vec();
        let bit_len = (message.len() as u64).wrapping_mul(8);
        data.push(0x80);
        while data.len() % 64 != 56 {
            data.push(0);
        }
        data.extend_from_slice(&bit_len.to_le_bytes());
        for chunk in data.chunks_exact(64) {
            let words: Vec<u32> = chunk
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
                let f = f
                    .wrapping_add(a)
                    .wrapping_add(constants[i])
                    .wrapping_add(words[g]);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(f.rotate_left(SHIFTS[(i / 16) * 4 + i % 4]));
            }
            state = [
                state[0].wrapping_add(a),
                state[1].wrapping_add(b),
                state[2].wrapping_add(c),
                state[3].wrapping_add(d),
            ];
        }
        let mut digest = [0u8; 16];
        for (i, word) in state.iter().enumerate() {
            digest[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
        }
        digest
    }

    #[test]
    fn reference_md5_matches_rfc_1321_vector() {
        let digest: String = reference_md5(b"")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!("d41d8cd98f00b204e9800998ecf8427e", digest);
    }

    /// The primitives of the tests: only MD5 is implemented.
    struct ReferencePrimitives;

    #[derive(Clone)]
    struct Md5State {
        data: Vec<u8>,
    }

    impl HashState for Md5State {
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

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            panic!("SHA-1 is not used by these tests")
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            Box::new(Md5State { data: Vec::new() })
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    /// The batched request of the real fetcher: the shard that has prefix 0000.
    const SHARD_URL: &[u8] =
        b"https://www.gstatic.com/chrome/autofill/password_generation_specs/1/0000";

    /// The pending downloads of [`FakeDownloader`]: the URL, the completion, and
    /// the handle that keeps the request alive.
    #[derive(Default)]
    struct DownloaderState {
        pending: Vec<(Vec<u8>, DownloadCallback, DownloadHandle)>,
    }

    /// The `SpecDownloader` of the tests. Requests stay pending until the test
    /// answers them with [`answer_pending_request`].
    struct FakeDownloader {
        state: Rc<RefCell<DownloaderState>>,
    }

    impl SpecDownloader for FakeDownloader {
        fn download_to_string_of_unbounded_size(
            &self,
            url: &GURL,
            on_complete: DownloadCallback,
        ) -> DownloadHandle {
            self.state
                .borrow_mut()
                .pending
                .push((url.spec().to_vec(), on_complete, Box::new(())));
            Box::new(())
        }
    }

    /// `SimulateResponseForPendingRequest`: answers the first pending request
    /// for `url` with `body`. Returns false if there is none.
    fn answer_pending_request(state: &RefCell<DownloaderState>, url: &[u8], body: Vec<u8>) -> bool {
        let entry = {
            let mut state = state.borrow_mut();
            let Some(index) = state.pending.iter().position(|(u, _, _)| u == url) else {
                return false;
            };
            state.pending.remove(index)
        };
        let (_, on_complete, _handle) = entry;
        on_complete(Some(body), OK);
        true
    }

    fn new_service_with_downloader(
        queue: TaskQueue,
        state: Rc<RefCell<DownloaderState>>,
    ) -> PasswordRequirementsService {
        let url_loader: Rc<dyn SpecDownloader> = Rc::new(FakeDownloader { state });
        create_password_requirements_service(
            Some(url_loader),
            Rc::new(ReferencePrimitives),
            Rc::new(RuleList::new(&["com"], &[])),
            queue,
            &BTreeMap::new(),
        )
    }

    /// The service holder of the lifetime tests. The callback takes the service
    /// out of it, as `service.reset()` does in the C++ test.
    type ServiceHolder = Rc<RefCell<Option<PasswordRequirementsService>>>;

    fn shard_with_min_length(host: &str, min_length: u32) -> Vec<u8> {
        let mut shard = PasswordRequirementsShard::default();
        shard.specs.insert(
            host.to_owned(),
            PasswordRequirementsSpec {
                min_length: Some(min_length),
                ..PasswordRequirementsSpec::default()
            },
        );
        shard.encode()
    }

    /// Creates the service, asks for `a.example.com` and prefetches
    /// `b.example.com`, which is batched with it. The callback of `a` destroys
    /// the service.
    fn start_batched_lookups(
        queue: &TaskQueue,
        downloads: &Rc<RefCell<DownloaderState>>,
    ) -> ServiceHolder {
        let service: ServiceHolder = Rc::new(RefCell::new(Some(new_service_with_downloader(
            queue.clone(),
            downloads.clone(),
        ))));
        let holder = service.clone();
        if let Some(service) = service.borrow_mut().as_mut() {
            service.fetch_password_requirements_spec(
                &gurl("https://a.example.com/"),
                Box::new(move |_spec| {
                    holder.borrow_mut().take();
                }),
            );
        }
        if let Some(service) = service.borrow_mut().as_mut() {
            service.prefetch_spec(&gurl("https://b.example.com/"));
        }
        service
    }

    #[test]
    fn destroy_in_fetch_callback_with_batched_prefetch_spec_on_complete() {
        let queue = TaskQueue::default();
        let downloads = Rc::new(RefCell::new(DownloaderState::default()));
        let service = start_batched_lookups(&queue, &downloads);
        assert_eq!(1, downloads.borrow().pending.len());

        let shard = shard_with_min_length("b.example.com", 12);
        assert!(answer_pending_request(&downloads, SHARD_URL, shard));

        assert!(service.borrow().is_none());
    }

    #[test]
    fn destroy_in_fetch_callback_with_batched_prefetch_spec_on_timeout() {
        let queue = TaskQueue::default();
        let downloads = Rc::new(RefCell::new(DownloaderState::default()));
        let service = start_batched_lookups(&queue, &downloads);
        assert_eq!(1, downloads.borrow().pending.len());

        // Matches the default fetch timeout in `CreatePasswordRequirementsService()`.
        queue.fast_forward_by(TimeDelta::from_millis(5000));

        assert!(service.borrow().is_none());
    }
}
