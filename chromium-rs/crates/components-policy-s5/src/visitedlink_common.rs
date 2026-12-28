// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visitedlink/common/visitedlink_common.{h,cc}`.
//!
//! The C++ class reads a hash table that lives in shared memory. Here the
//! table is owned: the caller sets it with [`VisitedLinkCommon::set_table`].
//! The MD5 hashes need an `ObsoletePrimitives` implementation and the URL
//! functions need a `UrlFunctions` value, which every method takes as
//! arguments, through [`Dependencies`].

use components_history_s1::visited_link::{create_pseudo_partitioned_link, VisitedLink};
use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `visitedlink::LinkSalt`.
pub type LinkSalt = [u8; 8];

/// A number that identifies the URL.
pub type Fingerprint = u64;

/// A hash value of a fingerprint.
pub type Hash = i32;

/// A fingerprint that does not exist.
pub const NULL_FINGERPRINT: Fingerprint = 0;

/// A hash value that does not exist.
pub const NULL_HASH: Hash = -1;

/// The constant salt used for pseudo-partitioned visited links. It is used by
/// Android WebView (crbug.com/506963484).
pub const PSEUDO_PARTITIONED_CONSTANT_SALT: u64 = 0;

/// The collaborators of the hash functions.
pub struct Dependencies<'a, D: UrlFunctions> {
    /// The MD5 primitive (`crypto::obsolete::Md5`).
    pub md5: &'a dyn ObsoletePrimitives,
    /// The URL functions (`url::`), which `GURL` and `Origin` need.
    pub url: &'a D,
    /// The public suffixes, for `CreatePseudoPartitionedLink`.
    pub suffixes: &'a dyn SuffixSet,
}

/// `MakeMd5HasherForVisitedLink`.
///
/// # Panics
///
/// Panics if the primitive cannot start the hash (`CHECK` in C++).
pub fn make_md5_hasher_for_visited_link(primitives: &dyn ObsoletePrimitives) -> Md5 {
    Md5::new(primitives)
}

/// `ConvertDigestToFingerprint`: the first eight bytes of the digest, in
/// native byte order.
fn convert_digest_to_fingerprint(digest: [u8; Md5::SIZE]) -> Fingerprint {
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_ne_bytes(first)
}

/// `visitedlink::VisitedLinkCommon`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisitedLinkCommon {
    /// The items of the hash table. The C++ holds a span into shared memory.
    hash_table: Vec<Fingerprint>,
    /// Salt used for each URL when computing the fingerprint.
    salt: LinkSalt,
    /// If true, unpartitioned queries (`IsVisited(URL)`) are resolved with the
    /// pseudo-partitioned fingerprint.
    is_pseudo_partitioned: bool,
}

impl VisitedLinkCommon {
    /// `VisitedLinkCommon()`: an empty table, a zero salt, not pseudo
    /// partitioned.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the hash table that the lookups read.
    pub fn set_table(&mut self, hash_table: Vec<Fingerprint>) {
        self.hash_table = hash_table;
    }

    /// Sets the salt for unpartitioned fingerprints.
    pub fn set_salt(&mut self, salt: LinkSalt) {
        self.salt = salt;
    }

    /// Sets whether unpartitioned queries use the pseudo-partitioned
    /// fingerprint.
    pub fn set_pseudo_partitioned(&mut self, pseudo_partitioned: bool) {
        self.is_pseudo_partitioned = pseudo_partitioned;
    }

    /// `GetUsageStatistics`: the table length and the fingerprints.
    pub fn get_usage_statistics(&self) -> (i32, &[Fingerprint]) {
        (self.table_length(), &self.hash_table)
    }

    /// `ComputeURLFingerprint(canonical_url)`: with the salt of this object.
    pub fn compute_url_fingerprint(
        &self,
        md5: &dyn ObsoletePrimitives,
        canonical_url: &[u8],
    ) -> Fingerprint {
        Self::compute_url_fingerprint_with_salt(md5, canonical_url, self.salt)
    }

    /// `ComputeURLFingerprint(canonical_url, salt)`.
    ///
    /// # Panics
    ///
    /// Panics if the primitive cannot start the hash.
    pub fn compute_url_fingerprint_with_salt(
        md5: &dyn ObsoletePrimitives,
        canonical_url: &[u8],
        salt: LinkSalt,
    ) -> Fingerprint {
        debug_assert!(
            !canonical_url.is_empty(),
            "Canonical URLs should not be empty"
        );
        let mut hasher = make_md5_hasher_for_visited_link(md5);
        hasher.update(&salt);
        hasher.update(canonical_url);
        convert_digest_to_fingerprint(hasher.finish())
    }

    /// `ComputePseudoPartitionedFingerprint`: the URL is put into all three
    /// partition key components, with the constant salt.
    pub fn compute_pseudo_partitioned_fingerprint<D: UrlFunctions>(
        deps: &Dependencies<'_, D>,
        canonical_url: &[u8],
    ) -> Fingerprint {
        let url = GURL::from_bytes(deps.url, canonical_url);
        let link = create_pseudo_partitioned_link(deps.url, deps.suffixes, &url);
        if !link.is_valid() {
            return NULL_FINGERPRINT;
        }
        Self::compute_partitioned_fingerprint_for_link(
            deps.md5,
            &link,
            PSEUDO_PARTITIONED_CONSTANT_SALT,
        )
    }

    /// `ComputePartitionedFingerprint(link, salt)`.
    pub fn compute_partitioned_fingerprint_for_link(
        md5: &dyn ObsoletePrimitives,
        link: &VisitedLink,
        salt: u64,
    ) -> Fingerprint {
        Self::compute_partitioned_fingerprint(
            md5,
            link.link_url.spec(),
            &link.top_level_site,
            &link.frame_origin,
            salt,
        )
    }

    /// `ComputePartitionedFingerprint(canonical_link_url, top_level_site,
    /// frame_origin, salt)`.
    pub fn compute_partitioned_fingerprint(
        md5: &dyn ObsoletePrimitives,
        canonical_link_url: &[u8],
        top_level_site: &SchemefulSite,
        frame_origin: &Origin,
        salt: u64,
    ) -> Fingerprint {
        debug_assert!(
            !canonical_link_url.is_empty(),
            "Canonical link URLs should not be empty"
        );
        debug_assert!(
            !top_level_site.opaque(),
            "Do not call ComputePartitionedFingerprint with an opaque top-level site."
        );
        debug_assert!(
            !frame_origin.opaque(),
            "Do not call ComputePartitionedFingerprint with an opaque frame origin."
        );
        let mut hasher = make_md5_hasher_for_visited_link(md5);
        // Salt the hash.
        hasher.update(&salt.to_ne_bytes());
        // Add the link url.
        hasher.update(canonical_link_url);
        // Add the serialized schemeful top-level site.
        hasher.update(&top_level_site.serialize());
        // Add the serialized frame origin.
        hasher.update(&frame_origin.serialize());
        convert_digest_to_fingerprint(hasher.finish())
    }

    /// `HashFingerprint(fingerprint, table_length)`: the lookup position.
    pub fn hash_fingerprint(fingerprint: Fingerprint, table_length: i32) -> Hash {
        if table_length == 0 {
            return NULL_HASH;
        }
        // `fingerprint % table_length` is in `[0, table_length)`.
        let position = fingerprint % u64::from(table_length.unsigned_abs());
        Hash::try_from(position).unwrap_or(NULL_HASH)
    }

    /// `HashFingerprint(fingerprint)`: with the length of the current table.
    pub fn hash_fingerprint_in_table(&self, fingerprint: Fingerprint) -> Hash {
        Self::hash_fingerprint(fingerprint, self.table_length())
    }

    /// `FingerprintAt`: the fingerprint at `table_offset`, or
    /// `NULL_FINGERPRINT` if the table is empty or the offset is outside it.
    pub fn fingerprint_at(&self, table_offset: i32) -> Fingerprint {
        if self.hash_table.is_empty() {
            return NULL_FINGERPRINT;
        }
        usize::try_from(table_offset)
            .ok()
            .and_then(|offset| self.hash_table.get(offset).copied())
            .unwrap_or(NULL_FINGERPRINT)
    }

    /// `table_length()`: the number of items in the table.
    ///
    /// # Panics
    ///
    /// Panics if the table has more items than `i32::MAX` (`checked_cast`).
    pub fn table_length(&self) -> i32 {
        i32::try_from(self.hash_table.len()).expect("table length does not fit in i32")
    }

    /// `IsVisited(canonical_url)`.
    pub fn is_visited<D: UrlFunctions>(
        &self,
        deps: &Dependencies<'_, D>,
        canonical_url: &[u8],
    ) -> bool {
        if canonical_url.is_empty() || self.hash_table.is_empty() {
            return false;
        }
        if self.is_pseudo_partitioned {
            let fingerprint = Self::compute_pseudo_partitioned_fingerprint(deps, canonical_url);
            return self.is_visited_fingerprint(fingerprint);
        }
        let fingerprint = self.compute_url_fingerprint(deps.md5, canonical_url);
        self.is_visited_fingerprint(fingerprint)
    }

    /// `IsVisited(const GURL& url)`.
    pub fn is_visited_url<D: UrlFunctions>(&self, deps: &Dependencies<'_, D>, url: &GURL) -> bool {
        self.is_visited(deps, url.spec())
    }

    /// `IsVisited(link, salt)`: for a partitioned table, with the origin salt.
    pub fn is_visited_link(
        &self,
        md5: &dyn ObsoletePrimitives,
        link: &VisitedLink,
        salt: u64,
    ) -> bool {
        if self.hash_table.is_empty() || !link.is_valid() {
            return false;
        }
        let fingerprint = Self::compute_partitioned_fingerprint_for_link(md5, link, salt);
        self.is_visited_fingerprint(fingerprint)
    }

    /// `IsVisited(link_url, top_level_site, frame_origin, salt)`.
    pub fn is_visited_partitioned(
        &self,
        md5: &dyn ObsoletePrimitives,
        link_url: GURL,
        top_level_site: SchemefulSite,
        frame_origin: Origin,
        salt: u64,
    ) -> bool {
        let link = VisitedLink {
            link_url,
            top_level_site,
            frame_origin,
        };
        self.is_visited_link(md5, &link, salt)
    }

    /// `IsVisited(Fingerprint)`: searches the table with linear probing.
    pub fn is_visited_fingerprint(&self, fingerprint: Fingerprint) -> bool {
        self.is_visited_fingerprint_recording(fingerprint, &|_, _| {})
    }

    /// `IsVisited(Fingerprint)`, which records the number of collisions with
    /// the histogram `History.VisitedLinks.WebView.LookupCollisionCount2` via
    /// `record`.
    ///
    /// # Panics
    ///
    /// Panics if the search wraps around without an empty slot, which
    /// `AddFingerprint` prevents (`NOTREACHED` in C++).
    pub fn is_visited_fingerprint_recording(
        &self,
        fingerprint: Fingerprint,
        record: &dyn Fn(&str, i64),
    ) -> bool {
        // Go through the table until the item or an empty spot is found. This
        // terminates as long as the table is not full.
        let first_hash = self.hash_fingerprint_in_table(fingerprint);
        let mut cur_hash = first_hash;
        let mut collision_count: i64 = 0;
        loop {
            let cur_fingerprint = self.fingerprint_at(cur_hash);
            // Search for a fingerprint match.
            if cur_fingerprint == NULL_FINGERPRINT || cur_fingerprint == fingerprint {
                record(
                    "History.VisitedLinks.WebView.LookupCollisionCount2",
                    collision_count,
                );
                // Match or end of sequence found.
                return cur_fingerprint == fingerprint;
            }
            // This spot was taken by another item, search the next position.
            collision_count += 1;
            cur_hash += 1;
            if cur_hash == self.table_length() {
                cur_hash = 0;
            }
            assert!(cur_hash != first_hash, "visited link table is full");
        }
    }
}
