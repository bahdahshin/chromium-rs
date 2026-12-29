// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `net/dns/host_resolver_cache_unittest.cc`, see `super`.

use super::*;

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use net_base_s1::registry_controlled_domain::RuleList;

/// Restores `value` into `cache`, with the default features and no rules for
/// public suffixes.
fn restore(cache: &mut HostResolverCache, value: &Value) -> bool {
    let deps = url_parse_s1::Url::default();
    cache.restore_from_value(
        value,
        &NoNames,
        &deps,
        &RuleList::new(&[], &[]),
        &FeatureList::default(),
    )
}

/// The entries of a serialized cache, which is a list.
fn entry_count(value: &Value) -> usize {
    match value {
        Value::List(list) => list.len(),
        _ => panic!("the serialized cache is a list"),
    }
}

/// The first entry of a serialized cache, as a dict to change.
fn first_entry_mut(value: &mut Value) -> &mut chromium_base::value::Dict {
    let Value::List(list) = value else {
        panic!("the serialized cache is a list")
    };
    let Some(Value::Dict(dict)) = list.first_mut() else {
        panic!("the first entry is a dict")
    };
    dict
}

#[test]
fn serialize_and_deserialize() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let endpoints = vec![ipv6_endpoint("::1")];
    let expiration = fx.now() + TimeDelta::from_hours(2);
    let key = anonymous();
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            expiration,
            Source::Dns,
            endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );

    let value = cache.serialize(&NoNames);
    assert_eq!(entry_count(&value), 1);

    let mut restored_cache = fx.cache();
    assert!(restore(&mut restored_cache, &value));

    // The restored result is stale by generation.
    let got = restored_cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, None)
        .expect("a stale hit");
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: None,
            timed_expiration: Some(expiration),
        },
        &endpoints,
        &[],
        &[],
    );
    check_stale(&got, None, true);
}

/// An entry whose anonymization key cannot be read (for example one written by
/// an older version) is skipped, and the entries after it are restored.
#[test]
fn deserialize_skips_entry_with_invalid_network_anonymization_key() {
    let fx = Fixture::new();
    let (name1, name2) = ("foo1.test", "foo2.test");
    let endpoints = vec![ipv6_endpoint("::1")];
    let expiration = fx.now() + TimeDelta::from_hours(2);
    let key = anonymous();

    // Each entry is serialized from its own cache, so their order is known.
    let mut entries = Vec::new();
    for name in [name1, name2] {
        let mut cache = fx.cache();
        cache.set(
            data_box(
                name,
                AAAA,
                fx.now_ticks() + TimeDelta::from_hours(2),
                expiration,
                Source::Dns,
                endpoints.clone(),
            ),
            &key,
            NO_NETWORK,
            DNS,
            false,
        );
        let value = cache.serialize(&NoNames);
        assert_eq!(entry_count(&value), 1);
        let Value::List(mut list) = value else {
            unreachable!("checked above")
        };
        entries.push(list.remove(0));
    }

    // Replace the first entry's anonymization key with one that cannot be read.
    let mut first = Value::List(vec![entries.remove(0)]);
    first_entry_mut(&mut first).insert(
        "network_anonymization_key".to_owned(),
        Value::List(vec![Value::String("This entry is not valid".to_owned())]),
    );
    let mut all = match first {
        Value::List(list) => list,
        _ => unreachable!("built above"),
    };
    all.push(entries.remove(0));
    let serialized = Value::List(all);

    let mut restored_cache = fx.cache();
    assert!(restore(&mut restored_cache, &serialized));

    // The entry with the invalid key is skipped, and the next one is restored.
    assert_eq!(restored_cache.size_for_testing(), 1);
    assert!(restored_cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let got = restored_cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a stale hit");
    check_data(
        got.result,
        &Want {
            name: name2,
            qtype: AAAA,
            source: Source::Dns,
            expiration: None,
            timed_expiration: Some(expiration),
        },
        &endpoints,
        &[],
        &[],
    );
    check_stale(&got, None, true);
}

/// A result with a transient anonymization key is not written for persistence.
#[test]
fn transient_anonymization_key_not_serialized() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            fx.now() + TimeDelta::from_hours(2),
            Source::Dns,
            vec![ipv6_endpoint("::1")],
        ),
        &NetworkAnonymizationKey::create_transient(),
        NO_NETWORK,
        DNS,
        false,
    );
    assert_eq!(entry_count(&cache.serialize(&NoNames)), 0);
}

/// Results for a specific network are written for logging, with the network,
/// but not for persistence.
#[test]
fn serialization_preserves_target_network_only_for_logging() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let key = anonymous();
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            fx.now() + TimeDelta::from_hours(2),
            Source::Dns,
            vec![ipv6_endpoint("::1")],
        ),
        &key,
        NETWORK_100,
        DNS,
        false,
    );

    let value = cache.serialize_for_logging(&NoNames);
    let Value::Dict(dict) = &value else {
        panic!("the logging form is a dict")
    };
    let Some(Value::List(entries)) = dict.get("entries") else {
        panic!("the entries are a list")
    };
    assert_eq!(entries.len(), 1);
    let Value::Dict(entry) = &entries[0] else {
        panic!("an entry is a dict")
    };
    assert_eq!(
        entry.get("target_network"),
        Some(&Value::String("100".to_owned()))
    );

    // Persistence leaves out the entry for a specific network.
    assert_eq!(entry_count(&cache.serialize(&NoNames)), 0);
}

/// Results already in the cache win over restored ones.
#[test]
fn deserialize_prefers_existing_results() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    let name = "foo.test";
    let expiration = fx.now() + TimeDelta::from_hours(2);
    let key = anonymous();
    cache.set(
        data_box(
            name,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            expiration,
            Source::Dns,
            vec![ipv6_endpoint("::1")],
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    let value = cache.serialize(&NoNames);
    assert_eq!(entry_count(&value), 1);

    let mut restored_cache = fx.cache();
    let existing_expiration = fx.now_ticks() + TimeDelta::from_hours(2);
    let endpoints = vec![ipv6_endpoint("2001:DB8::3")];
    restored_cache.set(
        data_box(
            name,
            AAAA,
            existing_expiration,
            expiration,
            Source::Dns,
            endpoints.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(restore(&mut restored_cache, &value));

    // The result from before the restore is kept, with its monotonic expiration.
    let got = restored_cache
        .lookup_stale(name, &key, NO_NETWORK, AAAA, DNS, None)
        .expect("a stale hit");
    check_not_stale(&got);
    check_data(
        got.result,
        &Want {
            name,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(existing_expiration),
            timed_expiration: Some(expiration),
        },
        &endpoints,
        &[],
        &[],
    );
}

/// Restoring stops at the maximum size, rather than evicting what is there.
#[test]
fn deserialize_stops_before_eviction() {
    let fx = Fixture::new();
    let name1 = "foo1.test";
    let name2 = "foo2.test";
    let endpoints1 = vec![ipv6_endpoint("::1")];
    let endpoints2 = vec![ipv6_endpoint("2001:DB8::3")];
    let expiration = fx.now() + TimeDelta::from_hours(2);
    let key = anonymous();

    let mut cache = fx.cache();
    cache.set(
        data_box(
            name1,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            expiration,
            Source::Dns,
            endpoints1.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    let value = cache.serialize(&NoNames);
    assert_eq!(entry_count(&value), 1);

    let mut restored_cache = fx.cache_with_max(1);
    restored_cache.set(
        data_box(
            name2,
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            expiration,
            Source::Dns,
            endpoints2.clone(),
        ),
        &key,
        NO_NETWORK,
        DNS,
        false,
    );
    assert!(restore(&mut restored_cache, &value));

    // Only the result from before the restore is there.
    assert!(restored_cache
        .lookup_stale(name1, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .is_none());
    let got = restored_cache
        .lookup_stale(name2, &key, NO_NETWORK, UNSPECIFIED, ANY, None)
        .expect("a hit");
    check_not_stale(&got);
    check_data(
        got.result,
        &Want {
            name: name2,
            qtype: AAAA,
            source: Source::Dns,
            expiration: Some(fx.now_ticks() + TimeDelta::from_hours(2)),
            timed_expiration: Some(expiration),
        },
        &endpoints2,
        &[],
        &[],
    );
}

/// Serializing for logging produces a dict, which cannot be restored.
#[test]
fn serialize_for_logging() {
    let fx = Fixture::new();
    let mut cache = fx.cache();
    cache.set(
        data_box(
            "foo.test",
            AAAA,
            fx.now_ticks() + TimeDelta::from_hours(2),
            fx.now() + TimeDelta::from_hours(2),
            Source::Dns,
            vec![ipv6_endpoint("::1")],
        ),
        &anonymous(),
        NO_NETWORK,
        DNS,
        false,
    );
    let value = cache.serialize_for_logging(&NoNames);
    assert!(matches!(value, Value::Dict(_)));
    assert!(!restore(&mut fx.cache(), &value));
}

/// The seed of the C++ fuzz test: a cache of 10 entries with one result, whose
/// serialization must restore to the same value. The C++ fuzz test also
/// mutates the value. That part is not ported.
#[test]
fn serialization_does_not_crash_for_seed() {
    let fx = Fixture::new();
    let mut seed_cache = fx.cache_with_max(10);
    seed_cache.set(
        data_box(
            "foo.test",
            A,
            fx.now_ticks() + ttl(),
            fx.now() + ttl(),
            Source::Dns,
            vec![endpoint(1, 2, 3, 4), endpoint(2, 3, 4, 5)],
        ),
        &anonymous(),
        NO_NETWORK,
        DNS,
        false,
    );
    let value = seed_cache.serialize(&NoNames);

    let mut cache = fx.cache_with_max(10);
    assert!(restore(&mut cache, &value));
    let reserialized = cache.serialize(&NoNames);
    if cache.at_max_size_for_testing() || value == reserialized {
        return;
    }
    let mut canonical_cache = fx.cache_with_max(10);
    assert!(restore(&mut canonical_cache, &reserialized));
    assert_eq!(canonical_cache.serialize(&NoNames), reserialized);
}
