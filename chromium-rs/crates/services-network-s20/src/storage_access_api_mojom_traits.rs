// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/storage_access_api_mojom_traits.{h,cc}`:
//! the `EnumTraits` of `net::StorageAccessApiStatus`.

use chromium_mojom::services::network::public::mojom::storage_access_api::StorageAccessApiStatus as Wire;
use net_log_s1::status::StorageAccessApiStatus;

/// `EnumTraits::ToMojom`.
pub fn to_mojom(status: StorageAccessApiStatus) -> Wire {
    match status {
        StorageAccessApiStatus::None => Wire::kNone,
        StorageAccessApiStatus::AccessViaApi => Wire::kAccessViaAPI,
    }
}

/// `EnumTraits::FromMojom`.
pub fn from_mojom(status: Wire) -> StorageAccessApiStatus {
    match status {
        Wire::kNone => StorageAccessApiStatus::None,
        Wire::kAccessViaAPI => StorageAccessApiStatus::AccessViaApi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_status() {
        for status in [
            StorageAccessApiStatus::None,
            StorageAccessApiStatus::AccessViaApi,
        ] {
            assert_eq!(from_mojom(to_mojom(status)), status);
        }
    }
}
