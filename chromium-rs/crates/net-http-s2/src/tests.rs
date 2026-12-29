// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the ported code. The expected values were derived from the C++.
//! The C++ unit tests that need the generated data are listed in lib.rs.

use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use net_base_s2::hash_value::{HashValue, HashValueTag, HashValueVector, SHA256HashValue};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use third_party_api::crypto::{Digest, HashKind};

use crate::decoder::{BitReader, HuffmanDecoder, PreloadDecoder};
use crate::dns_names_util::{
    dotted_name_to_network, is_valid_dns_name, is_valid_dns_record_name, network_to_dotted_name,
    network_to_dotted_name_from_reader, DomainNameComparator,
};
use crate::expiring_cache::{EvictionHandler, ExpiringCache, ExpiringCacheIterator};
use crate::key_pinning_state::{canonicalize_host, KeyPinningState, PkpState, PkpStatus};
use crate::key_pinning_state_dynamic::KeyPinningStateDynamic;
use crate::strong_key_requirements::{is_strong_public_key, EcCurve, PublicKeyType};
use crate::transport_security_persister::{get_commit_interval, TransportSecurityPersister};
use crate::transport_security_state::{
    StsState, StsStateIterator, TransportSecurityState, UpgradeMode,
};

/// A digest for the tests only. It is not SHA-256: it folds the bytes into 32
/// bytes, which is enough to tell the test hosts apart.
#[derive(Debug, Default)]
struct TestDigest;

impl Digest for TestDigest {
    fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 32];
        for (i, byte) in data.iter().enumerate() {
            let slot = i % 32;
            out[slot] = out[slot]
                .wrapping_mul(31)
                .wrapping_add(*byte)
                .wrapping_add(i as u8);
        }
        out
    }

    fn hmac(&self, kind: HashKind, _key: &[u8], data: &[u8]) -> Vec<u8> {
        self.hash(kind, data)
    }

    fn hkdf(
        &self,
        kind: HashKind,
        _secret: &[u8],
        _salt: &[u8],
        _info: &[u8],
        _len: usize,
    ) -> Vec<u8> {
        self.hash(kind, b"")
    }
}

fn digest() -> Arc<dyn Digest + Send + Sync> {
    Arc::new(TestDigest)
}

fn time_at(seconds: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(seconds)
}

#[test]
fn dotted_name_to_network_encodes_labels() {
    let wire = dotted_name_to_network("www.example.com", false).unwrap_or_default();
    assert_eq!(
        wire,
        [
            3, b'w', b'w', b'w', 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c', b'o', b'm',
            0,
        ]
    );
    // A trailing dot is accepted.
    assert_eq!(dotted_name_to_network("a.", false), Some(vec![1, b'a', 0]));
}

#[test]
fn dotted_name_to_network_rejects_bad_names() {
    assert_eq!(dotted_name_to_network("", false), None);
    assert_eq!(dotted_name_to_network(".", false), None);
    assert_eq!(dotted_name_to_network("a..b", false), None);
    let label63 = "a".repeat(63);
    let label64 = "a".repeat(64);
    assert!(dotted_name_to_network(&label63, false).is_some());
    assert!(dotted_name_to_network(&label64, false).is_none());
    // Labels of 63 bytes make up at most 255 bytes of wire name.
    let long = format!("{0}.{0}.{0}.{0}", label63);
    assert_eq!(dotted_name_to_network(&long, false), None);
    assert_eq!(dotted_name_to_network("a_b!", true), None);
}

#[test]
fn valid_names() {
    assert!(is_valid_dns_name("example.com"));
    assert!(is_valid_dns_record_name("example.com"));
    assert!(!is_valid_dns_record_name("localhost"));
    assert!(!is_valid_dns_record_name("127.0.0.1"));
    assert!(!is_valid_dns_record_name("[::1]"));
}

#[test]
fn network_to_dotted_name_decodes() {
    let wire = [3, b'w', b'w', b'w', 3, b'c', b'o', b'm', 0];
    assert_eq!(
        network_to_dotted_name(&wire, false),
        Some(b"www.com".to_vec())
    );
    // The terminating label is needed when `require_complete` is set.
    assert_eq!(network_to_dotted_name(&wire[..8], true), None);
    assert_eq!(
        network_to_dotted_name(&wire[..8], false),
        Some(b"www.com".to_vec())
    );
    // Compression is not allowed.
    assert_eq!(network_to_dotted_name(&[0xc0, 0x0c], false), None);
    // A label longer than the bytes left is malformed.
    assert_eq!(network_to_dotted_name(&[5, b'a'], false), None);
}

#[test]
fn network_to_dotted_name_reader_stops_at_the_root_label() {
    let bytes = [1, b'a', 0, 9];
    let mut reader = chromium_base::bytes::Reader::new(&bytes);
    assert_eq!(
        network_to_dotted_name_from_reader(&mut reader, false),
        Some(b"a".to_vec())
    );
    assert_eq!(reader.remaining(), &[9]);
}

#[test]
fn domain_name_comparator_ignores_ascii_case() {
    let comparator = DomainNameComparator;
    assert!(comparator.less(b"A.com", b"b.com"));
    assert!(!comparator.less(b"B.com", b"a.com"));
    assert!(!comparator.less(b"A.COM", b"a.com"));
    assert!(comparator.less(b"a", b"ab"));
}

#[test]
fn bit_reader_reads_bits_and_sizes() {
    let bytes = [0b1011_0000u8];
    let mut reader = BitReader::new(&bytes, 8);
    let mut value = 0u32;
    assert!(reader.read(3, &mut value));
    assert_eq!(value, 0b101);

    // "100" is 1, "101" is 2 and "110" is 3.
    let bytes = [0b1001_0111, 0b0000_0000];
    let mut reader = BitReader::new(&bytes, 16);
    let mut size = 0usize;
    assert!(reader.decode_size(&mut size));
    assert_eq!(size, 1);
    assert!(reader.decode_size(&mut size));
    assert_eq!(size, 2);
    assert!(reader.decode_size(&mut size));
    assert_eq!(size, 3);
}

#[test]
fn bit_reader_stops_at_the_end() {
    let bytes = [0xffu8];
    let mut reader = BitReader::new(&bytes, 8);
    let mut bit = false;
    for _ in 0..8 {
        assert!(reader.next_bit(&mut bit));
        assert!(bit);
    }
    assert!(!reader.next_bit(&mut bit));
    assert!(!reader.seek(8));
}

#[test]
fn huffman_decoder_reads_a_value() {
    // A root node whose "0" and "1" pointers are both values: 0x80 | 5 and
    // 0x80 | 6.
    let tree = [0x85u8, 0x86];
    let decoder = HuffmanDecoder::new(&tree);
    let bytes = [0b0100_0000u8];
    let mut reader = BitReader::new(&bytes, 8);
    assert_eq!(decoder.decode(&mut reader), Some(5));
    assert_eq!(decoder.decode(&mut reader), Some(6));
}

#[test]
fn preload_decoder_rejects_a_short_trie() {
    let tree = [0x85u8, 0x86];
    assert!(PreloadDecoder::new(&tree, &[0u8], 16, 0).is_none());
    assert!(PreloadDecoder::new(&tree, &[0u8, 0u8], 16, 0).is_some());
}

#[test]
fn expiring_cache_get_and_expiry() {
    let mut cache: ExpiringCache<&str, i32, i32> = ExpiringCache::new(2);
    cache.put("a", 1, &0, 10);
    assert_eq!(cache.get(&"a", &5), Some(&1));
    // At the expiration time the entry is expired.
    assert_eq!(cache.get(&"a", &10), None);
    assert!(cache.is_empty());
    assert_eq!(cache.max_entries(), 2);
}

#[test]
fn expiring_cache_compacts_expired_entries_first() {
    let mut cache: ExpiringCache<&str, i32, i32> = ExpiringCache::new(2);
    cache.put("a", 1, &0, 10);
    cache.put("b", 2, &0, 100);
    // The cache is full. `a` has expired, so it goes and `c` fits.
    cache.put("c", 3, &20, 100);
    assert_eq!(cache.size(), 2);
    assert_eq!(cache.get(&"a", &20), None);
    assert_eq!(cache.get(&"b", &20), Some(&2));
    assert_eq!(cache.get(&"c", &20), Some(&3));
}

#[test]
fn expiring_cache_evicts_the_first_key_when_nothing_expired() {
    let mut cache: ExpiringCache<&str, i32, i32> = ExpiringCache::new(2);
    cache.put("b", 2, &0, 100);
    cache.put("a", 1, &0, 100);
    cache.put("c", 3, &0, 100);
    assert_eq!(cache.get(&"a", &1), None);
    assert_eq!(cache.get(&"b", &1), Some(&2));
    assert_eq!(cache.get(&"c", &1), Some(&3));
}

#[test]
fn expiring_cache_iterates_in_key_order() {
    let mut cache: ExpiringCache<&str, i32, i32> = ExpiringCache::new(4);
    cache.put("b", 2, &0, 20);
    cache.put("a", 1, &0, 10);
    let mut iter = ExpiringCacheIterator::new(&cache);
    let mut keys = Vec::new();
    while iter.has_next() {
        keys.push(iter.key().copied().unwrap_or(""));
        iter.advance();
    }
    assert_eq!(keys, ["a", "b"]);
}

#[test]
fn expiring_cache_handler_sees_removals() {
    #[derive(Clone)]
    struct Recorder {
        calls: Arc<std::sync::Mutex<Vec<bool>>>,
    }
    impl EvictionHandler<&'static str, i32, i32> for Recorder {
        fn handle(&self, _key: &&'static str, _value: &i32, _exp: &i32, _now: &i32, on_get: bool) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(on_get);
            }
        }
    }
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorder = Recorder {
        calls: calls.clone(),
    };
    let mut cache = ExpiringCache::with_parts(4, crate::expiring_cache::StdLess, recorder);
    cache.put("a", 1, &0, 5);
    assert_eq!(cache.get(&"a", &5), None);
    assert_eq!(
        calls.lock().map(|c| c.clone()).unwrap_or_default(),
        vec![true]
    );
}

#[test]
fn strong_public_keys() {
    assert!(!is_strong_public_key(&PublicKeyType::Rsa {
        modulus_bits: 2048
    }));
    assert!(is_strong_public_key(&PublicKeyType::Rsa {
        modulus_bits: 3072
    }));
    assert!(!is_strong_public_key(&PublicKeyType::Ec {
        curve: EcCurve::Other
    }));
    assert!(is_strong_public_key(&PublicKeyType::Ec {
        curve: EcCurve::Secp384r1
    }));
    assert!(is_strong_public_key(&PublicKeyType::Ec {
        curve: EcCurve::Secp521r1
    }));
    assert!(is_strong_public_key(&PublicKeyType::MlDsa65));
    assert!(!is_strong_public_key(&PublicKeyType::Other));
}

#[test]
fn pkp_state_checks_pins() {
    let pin_a: SHA256HashValue = [1; 32];
    let pin_b: SHA256HashValue = [2; 32];
    let mut state = PkpState::default();
    assert!(!state.check_public_key_pins(&[]));
    // No pins: any non-empty chain is acceptable.
    assert!(state.check_public_key_pins(&[pin_a]));
    state.spki_hashes.insert(pin_a);
    assert!(state.check_public_key_pins(&[pin_a]));
    assert!(!state.check_public_key_pins(&[pin_b]));
    state.bad_spki_hashes.insert(pin_a);
    assert!(!state.check_public_key_pins(&[pin_a]));
    assert!(state.has_public_key_pins());
}

#[test]
fn canonicalize_host_lowercases_and_encodes() {
    assert_eq!(
        canonicalize_host("EXAMPLE.com"),
        dotted_name_to_network("example.com", true).unwrap_or_default()
    );
    assert!(canonicalize_host("a_b c").is_empty());
}

#[test]
fn dynamic_pins_apply_to_subdomains_only_with_include_subdomains() {
    let mut state = KeyPinningStateDynamic::new(digest());
    let hashes = vec![net_base_s2::hash_value::HashValue::new(
        net_base_s2::hash_value::HashValueTag::HashValueSha256,
        &[7u8; 32],
    )
    .unwrap()];
    state.add_hpkp("example.com", time_at(1_000_000_000_000), false, &hashes);

    let mut result = PkpState::default();
    assert!(state.get_pkp_state_at("example.com", &mut result, time_at(0)));
    assert!(result.spki_hashes.contains(&[7u8; 32]));
    assert!(!state.get_pkp_state_at("www.example.com", &mut result, time_at(0)));
    assert!(!state.get_pkp_state_at("example.com", &mut result, time_at(1_000_000_000_001)));
    assert_eq!(
        state.check_public_key_pins("example.com", true, &[[8u8; 32]]),
        PkpStatus::Violated
    );
}

#[test]
fn hsts_header_adds_dynamic_state() {
    let mut state = TransportSecurityState::new(digest());
    assert!(state.add_hsts_header("example.com", b"max-age=31536000; includeSubDomains"));
    assert!(!state.add_hsts_header("example.com", b"max-age=oops"));
    assert_eq!(state.num_sts_entries(), 1);

    let mut sts = StsState::default();
    assert!(state.get_dynamic_sts_state("www.example.com", &mut sts));
    assert_eq!(sts.upgrade_mode, UpgradeMode::ModeForceHttps);
    assert!(sts.include_subdomains);
    assert_eq!(sts.domain, "example.com");
    assert!(!state.get_dynamic_sts_state("other.com", &mut sts));
}

#[test]
fn hsts_max_age_zero_removes_the_state() {
    let mut state = TransportSecurityState::new(digest());
    state.add_hsts("example.com", time_at(i64::from(i32::MAX)), false);
    assert_eq!(state.num_sts_entries(), 1);
    // max-age=0 is the default mode, which does not force HTTPS, so the state
    // is removed.
    assert!(state.add_hsts_header("example.com", b"max-age=0"));
    assert_eq!(state.num_sts_entries(), 0);
}

#[test]
fn persister_round_trips_dynamic_state() {
    struct Writer {
        path: std::path::PathBuf,
        written: Vec<String>,
    }
    impl crate::transport_security_persister::ImportantFileWriter for Writer {
        fn path(&self) -> &std::path::Path {
            &self.path
        }
        fn has_pending_write(&self) -> bool {
            false
        }
        fn do_scheduled_write(&mut self) {}
        fn schedule_write(&mut self, _data: Option<String>) {}
        fn schedule_write_with_background_data_serializer(&mut self, _data: Option<String>) {}
        fn write_now(&mut self, data: String, on_write_finished: Option<Box<dyn FnOnce() + Send>>) {
            self.written.push(data);
            if let Some(callback) = on_write_finished {
                callback();
            }
        }
    }

    let mut state = TransportSecurityState::new(digest());
    state.add_hsts("example.com", time_at(4_000_000_000), true);
    let persister = TransportSecurityPersister::new(
        Writer {
            path: std::path::PathBuf::from("unused"),
            written: Vec::new(),
        },
        Arc::new(|task: Box<dyn FnOnce() + Send>| task()),
        &FeatureList::default(),
    );
    let json = persister.serialize_data(&state).unwrap_or_default();
    assert!(json.contains("\"version\":2"));
    assert!(json.contains("\"mode\":\"force-https\""));

    let mut loaded = TransportSecurityState::new(digest());
    crate::transport_security_persister::complete_load(&mut loaded, &json);
    assert_eq!(loaded.num_sts_entries(), 1);
    let mut sts = StsState::default();
    assert!(loaded.get_dynamic_sts_state("example.com", &mut sts));
    assert!(sts.include_subdomains);

    // An unknown version is ignored.
    let mut other = TransportSecurityState::new(digest());
    crate::transport_security_persister::complete_load(&mut other, "{\"version\":1,\"sts\":[]}");
    assert_eq!(other.num_sts_entries(), 0);
}

#[test]
fn commit_interval_defaults_to_ten_minutes() {
    assert_eq!(
        get_commit_interval(&FeatureList::default()),
        TimeDelta::from_minutes(10)
    );
}

#[test]
fn net_log_does_not_need_a_source() {
    let mut state = TransportSecurityState::new(digest());
    let net_log = NetLogWithSource::default();
    assert!(!state.should_upgrade_to_ssl("example.com", true, &net_log));
}

// The tests of dynamic state in `transport_security_state_unittest.cc`.

fn from_now(seconds: i64) -> Time {
    crate::time_now() + TimeDelta::from_secs(seconds)
}

fn upgrades(state: &mut TransportSecurityState, host: &str) -> bool {
    state.should_upgrade_to_ssl(host, true, &NetLogWithSource::default())
}

fn is_empty(state: &TransportSecurityState) -> bool {
    !StsStateIterator::new(state).has_next()
}

fn sample_hashes() -> HashValueVector {
    (1..4u8)
        .filter_map(|n| HashValue::new(HashValueTag::HashValueSha256, &[n; 32]))
        .collect()
}

fn state_with_dynamic_pins() -> TransportSecurityState {
    TransportSecurityState::new(digest())
        .with_key_pinning_state(Arc::new(KeyPinningStateDynamic::new(digest())))
}

#[test]
fn domain_name_oddities() {
    for added in ["example.com", "example.com."] {
        let mut state = TransportSecurityState::new(digest());
        assert!(!upgrades(&mut state, "example.com"));
        state.add_hsts(added, from_now(1000), true);
        for host in [
            "example.com",
            "example.com.",
            "sub.example.com",
            "sub.example.com.",
        ] {
            assert!(upgrades(&mut state, host), "{host}");
        }
        for host in [".example.com", "sub..example.com", "sub..example.com."] {
            assert!(!upgrades(&mut state, host), "{host}");
        }
    }
    for added in ["", "."] {
        let mut state = TransportSecurityState::new(digest());
        state.add_hsts(added, from_now(1000), true);
        for host in ["", ".", "...", "example.org"] {
            assert!(!upgrades(&mut state, host), "{host}");
        }
    }
}

#[test]
fn simple_and_case_matches() {
    let mut state = TransportSecurityState::new(digest());
    assert!(!upgrades(&mut state, "example.com"));
    state.add_hsts("EXample.coM", from_now(1000), false);
    assert!(upgrades(&mut state, "example.com"));
    assert!(upgrades(&mut state, "exAMPLE.Com"));
    assert!(state.should_ssl_errors_be_fatal("example.com", None));
    assert!(!upgrades(&mut state, "foo.example.com"));
    assert!(!state.should_ssl_errors_be_fatal("foo.example.com", None));
}

#[test]
fn subdomain_matches() {
    let mut state = TransportSecurityState::new(digest());
    assert!(!upgrades(&mut state, "example.test"));
    state.add_hsts("example.test", from_now(1000), true);
    for host in [
        "example.test",
        "foo.example.test",
        "foo.bar.example.test",
        "foo.bar.baz.example.test",
    ] {
        assert!(upgrades(&mut state, host), "{host}");
    }
    assert!(!upgrades(&mut state, "test"));
    assert!(!upgrades(&mut state, "notexample.test"));
}

#[test]
fn sts_subdomain_does_not_override() {
    let mut state = TransportSecurityState::new(digest());
    state.add_hsts("example.test", from_now(1000), true);
    state.add_hsts("foo.example.test", from_now(1000), false);
    assert!(upgrades(&mut state, "bar.foo.example.test"));
    // An expired entry is removed, and does not hide its parent.
    state.add_hsts("foo.example.test", from_now(-1000), false);
    assert!(upgrades(&mut state, "foo.example.test"));
    assert!(upgrades(&mut state, "bar.foo.example.test"));
}

#[test]
fn pkp_subdomain_carveout() {
    let mut state = state_with_dynamic_pins();
    assert!(state.add_hpkp("example.test", from_now(1000), true, &sample_hashes()));
    assert!(state.add_hpkp("foo.example.test", from_now(1000), false, &sample_hashes()));
    assert!(state.has_public_key_pins("example.test"));
    assert!(state.has_public_key_pins("foo.example.test"));
    // The carve-out covers the subdomains of `foo`.
    assert!(!state.has_public_key_pins("bar.foo.example.test"));
    assert!(state.should_ssl_errors_be_fatal("example.test", None));

    // An expired carve-out is ignored.
    assert!(state.add_hpkp("foo.example.test", from_now(-1000), false, &sample_hashes()));
    assert!(state.has_public_key_pins("foo.example.test"));
    assert!(state.has_public_key_pins("bar.foo.example.test"));
}

#[test]
fn pinning_bypass_for_local_trust_anchors() {
    let mut state = state_with_dynamic_pins();
    assert!(state.add_hpkp("example.test", from_now(1000), false, &sample_hashes()));
    let bad = [[9u8; 32]];
    assert_eq!(
        state.check_public_key_pins("example.test", false, &bad),
        PkpStatus::Bypassed
    );
    assert_eq!(
        state.check_public_key_pins("example.test", true, &bad),
        PkpStatus::Violated
    );
    assert!(state.set_enable_public_key_pinning_bypass_for_local_trust_anchors(false));
    assert_eq!(
        state.check_public_key_pins("example.test", false, &bad),
        PkpStatus::Violated
    );

    // Only a dynamic state takes pins.
    let mut dummy = TransportSecurityState::new(digest());
    assert!(!dummy.add_hpkp("example.test", from_now(1000), false, &sample_hashes()));
}

#[test]
fn expiration() {
    let mut state = TransportSecurityState::new(digest());
    state.add_hsts("example1.test", from_now(-1000), false);
    assert!(!is_empty(&state));
    assert!(!upgrades(&mut state, "example1.test"));
    assert!(is_empty(&state));

    state.add_hsts("example1.test", from_now(-1000), false);
    assert!(!is_empty(&state));
    assert!(!state.should_ssl_errors_be_fatal("example1.test", None));
    assert!(is_empty(&state));
}

#[test]
fn delete_dynamic_data() {
    let mut state = TransportSecurityState::new(digest());
    let now = crate::time_now();
    state.add_hsts("example.com", from_now(1000), false);
    for (start, end) in [
        (from_now(1000), Time::MAX),
        (from_now(-1000), now),
        (Time::default(), now),
    ] {
        state.delete_all_dynamic_data_between(start, end, Box::new(|| {}));
        assert!(upgrades(&mut state, "example.com"));
    }
    state.delete_all_dynamic_data_between(from_now(-1000), Time::MAX, Box::new(|| {}));
    assert!(!upgrades(&mut state, "example.com"));
    assert!(is_empty(&state));

    state.add_hsts("example1.test", from_now(1000), false);
    assert!(upgrades(&mut state, "example1.test"));
    assert!(!upgrades(&mut state, "example2.test"));
    assert!(state.delete_dynamic_data_for_host("example1.test"));
    assert!(!state.delete_dynamic_data_for_host("example1.test"));
    assert!(!upgrades(&mut state, "example1.test"));
}

#[test]
fn long_names() {
    let mut state = TransportSecurityState::new(digest());
    let name = "lookupByWaveIdHashAndWaveIdIdAndWaveIdDomainAndWaveletIdIdAnd\
                WaveletIdDomainAndBlipBlipid";
    assert!(!state.get_static_sts_state(name, &mut StsState::default()));
    assert!(!state.get_dynamic_sts_state(name, &mut StsState::default()));
    assert!(!state.get_pkp_state(name, &mut PkpState::default()));
}

#[test]
fn hsts_and_hpkp_are_independent() {
    let hashes = sample_hashes();
    let later = from_now(1000);
    let mut state = state_with_dynamic_pins();
    state.add_hsts("example1.test", later, true);
    assert!(state.add_hpkp("example1.test", later, false, &hashes));
    state.add_hsts("example2.test", later, false);
    assert!(state.add_hpkp("example2.test", later, true, &hashes));
    assert!(upgrades(&mut state, "foo.example1.test"));
    assert!(!state.has_public_key_pins("foo.example1.test"));
    assert!(!upgrades(&mut state, "foo.example2.test"));
    assert!(state.has_public_key_pins("foo.example2.test"));

    let mut state = state_with_dynamic_pins();
    state.add_hsts("example1.test", later, true);
    assert!(state.add_hpkp("foo.example1.test", later, false, &hashes));
    assert!(upgrades(&mut state, "foo.example1.test"));
    assert!(state.has_public_key_pins("foo.example1.test"));
    assert!(upgrades(&mut state, "example1.test"));
    assert!(!state.has_public_key_pins("example1.test"));

    state.add_hsts("example1.test", later, false);
    assert!(!upgrades(&mut state, "foo.example1.test"));
    assert!(state.has_public_key_pins("foo.example1.test"));

    state.add_hsts("foo.example2.test", later, false);
    assert!(state.add_hpkp("example2.test", later, true, &hashes));
    assert!(upgrades(&mut state, "foo.example2.test"));
    assert!(state.has_public_key_pins("foo.example2.test"));

    assert!(state.add_hpkp("example2.test", later, false, &hashes));
    assert!(upgrades(&mut state, "foo.example2.test"));
    assert!(!state.has_public_key_pins("foo.example2.test"));
}
