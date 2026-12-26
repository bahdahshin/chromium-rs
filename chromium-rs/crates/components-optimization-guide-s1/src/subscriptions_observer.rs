// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/subscriptions/subscriptions_observer.h`.

use super::commerce_subscription::CommerceSubscription;

/// `SubscriptionsObserver`. Observers are shared, so the methods take `&self`,
/// and an observer that keeps state uses interior mutability.
pub trait SubscriptionsObserver {
    /// Invoked when a subscribe request for `subscription` has finished.
    fn on_subscribe(&self, subscription: &CommerceSubscription, succeeded: bool);

    /// Invoked when an unsubscribe request for `subscription` has finished.
    fn on_unsubscribe(&self, subscription: &CommerceSubscription, succeeded: bool);
}
