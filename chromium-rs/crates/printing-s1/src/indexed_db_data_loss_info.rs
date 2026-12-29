// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/indexed_db_data_loss_info.h`.

use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBDataLoss;

/// `content::indexed_db::IndexedDBDataLossInfo`.
///
/// The C++ message is a `std::string`. Here it is a `String`, so it is UTF-8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexedDBDataLossInfo {
    pub status: IDBDataLoss,
    pub message: String,
}
