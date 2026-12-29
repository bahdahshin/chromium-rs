// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/risk_data_loader.h`.

/// `RiskDataLoader`: gathers risk data and provides it to a callback.
pub trait RiskDataLoader {
    /// Gathers risk data and provides it to `callback`.
    fn load_risk_data(&mut self, callback: Box<dyn FnOnce(&str)>);
}
