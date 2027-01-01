// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/extras/shared_dictionary/shared_dictionary_info.{h,cc}`: the
//! information about a shared dictionary that is stored in the SQLite database
//! of the compression dictionary transport feature.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use net_base_s2::hash_value::SHA256HashValue;
use url_s2::gurl::GURL;

/// `net::SharedDictionaryInfo`: a dictionary, as the database has it.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedDictionaryInfo {
    /// URL of the dictionary.
    url: GURL,
    /// The time of when the dictionary was received from the network layer.
    last_fetch_time: Time,
    /// The time of when the dictionary was received from the server. For cached
    /// responses, this time could be "far" in the past. If a dictionary is
    /// using an explicit "ttl" this will be the same as `last_fetch_time`.
    response_time: Time,
    /// The expiration time for the dictionary which was declared in
    /// 'use-as-dictionary' response header's `expires` option in seconds.
    expiration: TimeDelta,
    /// The matching path pattern for the dictionary which was declared in
    /// 'use-as-dictionary' response header's `match` option.
    match_pattern: Vec<u8>,
    /// The comma separated matching destinations for the dictionary which was
    /// declared in 'use-as-dictionary' response header's `match-dest` option.
    match_dest_string: Vec<u8>,
    /// The Id for the dictionary which was declared in 'use-as-dictionary'
    /// response header's `id` option.
    id: Vec<u8>,
    /// The time when the dictionary was last used.
    last_used_time: Time,
    /// The size of the dictionary binary.
    size: usize,
    /// The sha256 hash of the dictionary binary.
    hash: SHA256HashValue,
    /// The UnguessableToken used as a key in the DiskCache to store the
    /// dictionary binary.
    disk_cache_key_token: UnguessableToken,
    /// The primary key in SQLite database. This is `None` until it is stored to
    /// the database.
    primary_key_in_database: Option<i64>,
}

impl SharedDictionaryInfo {
    /// `SharedDictionaryInfo(...)`. The strings keep their bytes: a `match`
    /// or an `id` of a response header is not necessarily UTF-8.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        url: GURL,
        last_fetch_time: Time,
        response_time: Time,
        expiration: TimeDelta,
        match_pattern: &[u8],
        match_dest_string: &[u8],
        id: &[u8],
        last_used_time: Time,
        size: usize,
        hash: SHA256HashValue,
        disk_cache_key_token: UnguessableToken,
        primary_key_in_database: Option<i64>,
    ) -> Self {
        Self {
            url,
            last_fetch_time,
            response_time,
            expiration,
            match_pattern: match_pattern.to_vec(),
            match_dest_string: match_dest_string.to_vec(),
            id: id.to_vec(),
            last_used_time,
            size,
            hash,
            disk_cache_key_token,
            primary_key_in_database,
        }
    }

    pub fn url(&self) -> &GURL {
        &self.url
    }

    pub fn last_fetch_time(&self) -> Time {
        self.last_fetch_time
    }

    pub fn response_time(&self) -> Time {
        self.response_time
    }

    pub fn expiration(&self) -> TimeDelta {
        self.expiration
    }

    /// `match()`.
    pub fn match_pattern(&self) -> &[u8] {
        &self.match_pattern
    }

    pub fn match_dest_string(&self) -> &[u8] {
        &self.match_dest_string
    }

    pub fn id(&self) -> &[u8] {
        &self.id
    }

    pub fn last_used_time(&self) -> Time {
        self.last_used_time
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn hash(&self) -> &SHA256HashValue {
        &self.hash
    }

    pub fn disk_cache_key_token(&self) -> &UnguessableToken {
        &self.disk_cache_key_token
    }

    pub fn primary_key_in_database(&self) -> Option<i64> {
        self.primary_key_in_database
    }

    pub fn set_primary_key_in_database(&mut self, primary_key_in_database: i64) {
        self.primary_key_in_database = Some(primary_key_in_database);
    }

    pub fn set_response_time(&mut self, response_time: Time) {
        self.response_time = response_time;
    }

    pub fn set_last_fetch_time(&mut self, last_fetch_time: Time) {
        self.last_fetch_time = last_fetch_time;
    }

    pub fn set_last_used_time(&mut self, last_used_time: Time) {
        self.last_used_time = last_used_time;
    }

    /// `GetExpirationTime()`: `response_time_` plus `expiration_`.
    pub fn get_expiration_time(&self) -> Time {
        self.response_time + self.expiration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(response_time: Time, expiration: TimeDelta) -> SharedDictionaryInfo {
        SharedDictionaryInfo::new(
            url_s2::gurl::GURL::default(),
            Time::from_origin(TimeDelta::from_secs(10)),
            response_time,
            expiration,
            b"/foo/*",
            b"script",
            b"id\xff",
            Time::from_origin(TimeDelta::from_secs(20)),
            42,
            [7u8; 32],
            UnguessableToken::deserialize(1, 2).expect("non-zero token"),
            None,
        )
    }

    #[test]
    fn expiration_time_is_response_time_plus_expiration() {
        let info = sample(
            Time::from_origin(TimeDelta::from_secs(100)),
            TimeDelta::from_secs(5),
        );
        assert_eq!(
            info.get_expiration_time(),
            Time::from_origin(TimeDelta::from_secs(105))
        );
    }

    #[test]
    fn strings_keep_their_bytes() {
        let info = sample(Time::default(), TimeDelta::default());
        assert_eq!(info.id(), b"id\xff");
        assert_eq!(info.match_pattern(), b"/foo/*");
        assert_eq!(info.match_dest_string(), b"script");
    }

    #[test]
    fn setters_and_equality() {
        let mut info = sample(Time::default(), TimeDelta::default());
        let copy = info.clone();
        assert_eq!(info, copy);
        assert_eq!(info.primary_key_in_database(), None);
        info.set_primary_key_in_database(9);
        assert_eq!(info.primary_key_in_database(), Some(9));
        assert_ne!(info, copy);
    }
}
