// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/host_resolver_source.h and host_resolver_source.cc.

use chromium_base::value::Value;

/// `net::HostResolverSource`: the allowed result sources for HostResolver
/// requests. The integer values are used for serialization and must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostResolverSource {
    /// The resolver picks an appropriate source: DNS, multicast DNS, the hosts
    /// file, and so on.
    #[default]
    Any = 0,
    /// Results only from the system or OS, for example getaddrinfo().
    System = 1,
    /// Results only from DNS queries.
    Dns = 2,
    /// Results only from multicast DNS queries.
    MulticastDns = 3,
    /// No external sources. Only fast local sources such as the cache, the hosts
    /// file and IP literals. Resolves with this setting finish synchronously.
    LocalOnly = 4,
}

/// `HostResolverSource::MAX`.
pub const HOST_RESOLVER_SOURCE_MAX: HostResolverSource = HostResolverSource::LocalOnly;

/// `kHostResolverSources`: every value of the enum.
pub const HOST_RESOLVER_SOURCES: [HostResolverSource; 5] = [
    HostResolverSource::Any,
    HostResolverSource::System,
    HostResolverSource::Dns,
    HostResolverSource::MulticastDns,
    HostResolverSource::LocalOnly,
];

/// `net::ToValue(HostResolverSource)`: the integer value of `source`.
pub fn to_value(source: HostResolverSource) -> Value {
    Value::Int(source as i32)
}

/// `net::HostResolverSourceFromValue`: `None` if `value` is not an integer
/// in the range of the enum.
pub fn host_resolver_source_from_value(value: &Value) -> Option<HostResolverSource> {
    let value_int = value.as_int()?;
    if value_int < 0 || value_int > HOST_RESOLVER_SOURCE_MAX as i32 {
        return None;
    }
    HOST_RESOLVER_SOURCES
        .iter()
        .copied()
        .find(|source| *source as i32 == value_int)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_value_is_the_integer() {
        assert_eq!(to_value(HostResolverSource::Any), Value::Int(0));
        assert_eq!(to_value(HostResolverSource::LocalOnly), Value::Int(4));
    }

    #[test]
    fn from_value_round_trips_every_source() {
        for source in HOST_RESOLVER_SOURCES {
            assert_eq!(
                host_resolver_source_from_value(&to_value(source)),
                Some(source)
            );
        }
    }

    #[test]
    fn from_value_rejects_out_of_range_and_non_integers() {
        assert_eq!(host_resolver_source_from_value(&Value::Int(-1)), None);
        assert_eq!(host_resolver_source_from_value(&Value::Int(5)), None);
        assert_eq!(
            host_resolver_source_from_value(&Value::String("1".to_string())),
            None
        );
    }
}
