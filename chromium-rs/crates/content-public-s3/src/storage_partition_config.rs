// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/storage_partition_config.{h,cc}`: the key of a
//! storage partition, made of the partition domain, the partition name and
//! whether the partition is in memory.

use content_public_s2::browser_context::BrowserContext;
use std::fmt;

/// `content::StoragePartitionConfig::FallbackMode`. The values are the C++
/// enumerators in order, because `operator<<` prints them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FallbackMode {
    /// `kNone`.
    #[default]
    None = 0,
    /// `kFallbackPartitionOnDisk`.
    FallbackPartitionOnDisk = 1,
    /// `kFallbackPartitionInMemory`.
    FallbackPartitionInMemory = 2,
}

/// `content::StoragePartitionConfig`.
///
/// The fields are in the order of the C++ members, because the derived
/// comparisons (`operator==` and `operator<=>` in C++) compare them in that
/// order. The default value is the C++ default constructor: the default
/// partition, on disk.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoragePartitionConfig {
    partition_domain: String,
    partition_name: String,
    in_memory: bool,
    fallback_to_partition_domain_for_blob_urls: FallbackMode,
}

impl StoragePartitionConfig {
    /// `StoragePartitionConfig::CreateDefault(BrowserContext*)`: the default
    /// partition of `browser_context`. It is in memory when the context is
    /// off the record.
    pub fn create_default<B: BrowserContext + ?Sized>(browser_context: &B) -> Self {
        Self::new("", "", browser_context.is_off_the_record())
    }

    /// `StoragePartitionConfig::Create(BrowserContext*, string_view,
    /// string_view, bool)`. The partition is in memory when `in_memory` is set
    /// or when the context is off the record.
    ///
    /// # Panics
    ///
    /// Panics when `partition_domain` is empty. That is the C++ `CHECK`: the
    /// default partition is made with [`StoragePartitionConfig::create_default`].
    pub fn create<B: BrowserContext + ?Sized>(
        browser_context: &B,
        partition_domain: &str,
        partition_name: &str,
        in_memory: bool,
    ) -> Self {
        assert!(
            !partition_domain.is_empty(),
            "StoragePartitionConfig::Create needs a partition domain"
        );
        Self::new(
            partition_domain,
            partition_name,
            in_memory || browser_context.is_off_the_record(),
        )
    }

    /// The private constructor from (domain, name, in-memory), in C++ the
    /// `StoragePartitionConfig(string_view, string_view, bool)` constructor.
    fn new(partition_domain: &str, partition_name: &str, in_memory: bool) -> Self {
        Self {
            partition_domain: partition_domain.to_owned(),
            partition_name: partition_name.to_owned(),
            in_memory,
            fallback_to_partition_domain_for_blob_urls: FallbackMode::None,
        }
    }

    /// `partition_domain()`.
    pub fn partition_domain(&self) -> &str {
        &self.partition_domain
    }

    /// `partition_name()`.
    pub fn partition_name(&self) -> &str {
        &self.partition_name
    }

    /// `in_memory()`.
    pub fn in_memory(&self) -> bool {
        self.in_memory
    }

    /// `is_default()`: the partition has no domain.
    pub fn is_default(&self) -> bool {
        self.partition_domain.is_empty()
    }

    /// `set_fallback_to_partition_domain_for_blob_urls()`.
    ///
    /// The C++ `DCHECK`s, that a fallback is only set on a partition with a
    /// domain, are `debug_assert!`s here.
    pub fn set_fallback_to_partition_domain_for_blob_urls(&mut self, fallback: FallbackMode) {
        if fallback != FallbackMode::None {
            debug_assert!(!self.is_default());
            debug_assert!(!self.partition_domain.is_empty());
        }
        self.fallback_to_partition_domain_for_blob_urls = fallback;
    }

    /// `fallback_to_partition_domain_for_blob_urls()`.
    pub fn fallback_to_partition_domain_for_blob_urls(&self) -> FallbackMode {
        self.fallback_to_partition_domain_for_blob_urls
    }

    /// `GetFallbackForBlobUrls()`: the partition that blob URLs fall back to,
    /// or `None` when there is no fallback.
    pub fn get_fallback_for_blob_urls(&self) -> Option<StoragePartitionConfig> {
        if self.fallback_to_partition_domain_for_blob_urls == FallbackMode::None {
            return None;
        }
        Some(Self::new(
            &self.partition_domain,
            "",
            self.fallback_to_partition_domain_for_blob_urls
                == FallbackMode::FallbackPartitionInMemory,
        ))
    }
}

/// `operator<<(std::ostream&, const StoragePartitionConfig&)`.
impl fmt::Display for StoragePartitionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("{")?;
        if self.is_default() {
            f.write_str("default")?;
        } else {
            write!(f, "partition_domain='{}'", self.partition_domain)?;
            write!(f, " partition_name='{}'", self.partition_name)?;
            if self.in_memory {
                f.write_str(" in_memory")?;
            }
            let fallback_mode = self.fallback_to_partition_domain_for_blob_urls;
            if fallback_mode != FallbackMode::None {
                write!(f, " fallback_mode={}", fallback_mode as i32)?;
            }
        }
        f.write_str("}")
    }
}

/// `CreateStoragePartitionConfigForTesting(bool, const std::string&,
/// const std::string&)`. It is a friend of `StoragePartitionConfig` in the C++
/// header, and it is defined in `content/test/storage_partition_test_helpers.cc`.
/// It takes the private constructor, so it does not check the domain.
pub fn create_storage_partition_config_for_testing(
    in_memory: bool,
    partition_domain: &str,
    partition_name: &str,
) -> StoragePartitionConfig {
    StoragePartitionConfig::new(partition_domain, partition_name, in_memory)
}

#[cfg(test)]
mod tests {
    //! Port of `content/browser/storage_partition_config_unittest.cc`.

    use super::*;

    #[test]
    fn operator_less() {
        let c1 = StoragePartitionConfig::new("", "", false);
        let c2 = StoragePartitionConfig::new("", "", false);
        let c3 = StoragePartitionConfig::new("", "", true);
        let c4 = StoragePartitionConfig::new("a", "", true);
        let c5 = StoragePartitionConfig::new("b", "", true);
        let c6 = StoragePartitionConfig::new("", "abc", false);
        let c7 = StoragePartitionConfig::new("", "abc", true);
        let c8 = StoragePartitionConfig::new("a", "abc", false);
        let c9 = StoragePartitionConfig::new("a", "abc", true);

        // Basic comparison works.
        assert!(c1 < c3);
        assert!(c1 < c4);
        assert!(c3 < c4);
        assert!(c4 < c5);
        assert!(c4 < c8);
        assert!(c6 < c4);
        assert!(c6 < c7);
        assert!(c8 < c9);

        // Antisymmetry for each pair tested above.
        assert!(!(c3 < c1));
        assert!(!(c4 < c1));
        assert!(!(c4 < c3));
        assert!(!(c5 < c4));
        assert!(!(c8 < c4));
        assert!(!(c4 < c6));
        assert!(!(c7 < c6));
        assert!(!(c9 < c8));

        // Irreflexivity.
        assert!(!(c1 < c1));
        assert!(c8 == c8);
        assert!(!(c8 != c8));

        // Transitivity.
        assert!(c1 < c4);

        // Two identical elements obey strict weak ordering.
        assert!(!(c1 < c2) && !(c2 < c1));
    }

    #[test]
    fn create_for_testing_matches_constructor() {
        let config = create_storage_partition_config_for_testing(true, "a", "abc");
        assert_eq!(config.partition_domain(), "a");
        assert_eq!(config.partition_name(), "abc");
        assert!(config.in_memory());
        assert_eq!(config, StoragePartitionConfig::new("a", "abc", true));
    }

    #[test]
    fn display_default_and_fallback() {
        let default = StoragePartitionConfig::new("", "", false);
        assert_eq!(default.to_string(), "{default}");

        let mut config = StoragePartitionConfig::new("a", "abc", true);
        config
            .set_fallback_to_partition_domain_for_blob_urls(FallbackMode::FallbackPartitionOnDisk);
        assert_eq!(
            config.to_string(),
            "{partition_domain='a' partition_name='abc' in_memory fallback_mode=1}"
        );
    }

    #[test]
    fn fallback_for_blob_urls_keeps_domain() {
        let mut config = StoragePartitionConfig::new("a", "abc", false);
        assert!(config.get_fallback_for_blob_urls().is_none());
        config.set_fallback_to_partition_domain_for_blob_urls(
            FallbackMode::FallbackPartitionInMemory,
        );
        let fallback = config.get_fallback_for_blob_urls().expect("fallback");
        assert_eq!(fallback, StoragePartitionConfig::new("a", "", true));
    }
}
