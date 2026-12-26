// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/shared_dictionary/shared_dictionary_constants.h` and `.cc`.

use std::cell::Cell;

/// `network::shared_dictionary::kDictionaryMaxCountPerNetworkContext`: the
/// total dictionary count limit per network context.
pub const kDictionaryMaxCountPerNetworkContext: u64 = 1000;

/// `network::shared_dictionary::kDictionaryIdMaxLength`: the max length of a
/// dictionary id.
pub const kDictionaryIdMaxLength: u64 = 1024;

/// The size limit per shared dictionary, 100 MiB.
const kDictionarySizeLimit: usize = 100 * 1024 * 1024;

/// `network::shared_dictionary::kUseAsDictionaryHeaderName`: the header name of
/// "use-as-dictionary".
pub const kUseAsDictionaryHeaderName: &str = "use-as-dictionary";

/// `kOptionNameMatch`: the dictionary option name of "match".
pub const kOptionNameMatch: &str = "match";

/// `kOptionNameMatchDest`: the dictionary option name of "match-dest".
pub const kOptionNameMatchDest: &str = "match-dest";

/// `kOptionNameType`: the dictionary option name of "type".
pub const kOptionNameType: &str = "type";

/// `kOptionNameId`: the dictionary option name of "id".
pub const kOptionNameId: &str = "id";

/// `kOptionNameTTL`: the dictionary option name of "ttl".
pub const kOptionNameTTL: &str = "ttl";

thread_local! {
    /// `g_dictionary_size_limit`. A global in C++, per thread here, so that
    /// tests on several threads do not change each other's limit.
    static DICTIONARY_SIZE_LIMIT: Cell<usize> = const { Cell::new(kDictionarySizeLimit) };
}

/// `network::shared_dictionary::GetDictionarySizeLimit()`: the size limit of a
/// shared dictionary.
pub fn get_dictionary_size_limit() -> usize {
    DICTIONARY_SIZE_LIMIT.with(Cell::get)
}

/// Returned by [`set_dictionary_size_limit_for_testing`]. When it is dropped,
/// the size limit is reset to its default, as the `ScopedClosureRunner` of C++.
#[must_use]
pub struct ScopedDictionarySizeLimit {
    _private: (),
}

impl Drop for ScopedDictionarySizeLimit {
    fn drop(&mut self) {
        DICTIONARY_SIZE_LIMIT.with(|limit| limit.set(kDictionarySizeLimit));
    }
}

/// `network::shared_dictionary::SetDictionarySizeLimitForTesting(size_t)`:
/// changes the size limit, and returns a guard that resets it when dropped.
pub fn set_dictionary_size_limit_for_testing(
    dictionary_size_limit: usize,
) -> ScopedDictionarySizeLimit {
    DICTIONARY_SIZE_LIMIT.with(|limit| limit.set(dictionary_size_limit));
    ScopedDictionarySizeLimit { _private: () }
}
