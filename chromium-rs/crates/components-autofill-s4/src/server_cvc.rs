// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/payments/server_cvc.h`.

use chromium_base::time::Time;

/// The CVC of a server credit card, with the card's instrument id and the time
/// of the most recent update. The C++ `operator==` compares all three fields,
/// as the derived `PartialEq` does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerCvc {
    /// A server generated id to identify the corresponding credit card.
    pub instrument_id: i64,
    /// The CVC value of the card. A `std::u16string` in C++.
    pub cvc: String,
    /// The timestamp of the most recent update to the data entry.
    pub last_updated_timestamp: Time,
}
