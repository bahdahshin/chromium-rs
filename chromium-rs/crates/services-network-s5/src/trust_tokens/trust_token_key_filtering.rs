// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/trust_token_key_filtering.{h,cc}`.

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenVerificationKey;

/// `network::RetainSoonestToExpireTrustTokenKeys`: removes the keys that have
/// expired at `now` (the C++ `base::Time::Now()`, passed in here), then keeps
/// only the `num_keys_to_keep` keys that expire soonest. Keys with the same
/// expiry are ordered by body.
pub fn retain_soonest_to_expire_trust_token_keys(
    keys: &mut Vec<TrustTokenVerificationKey>,
    num_keys_to_keep: usize,
    now: Time,
) {
    keys.retain(|key| key.expiry > now);
    // A count of at least the size keeps all keys that have not expired.
    if keys.len() <= num_keys_to_keep {
        return;
    }
    keys.sort_by(|lhs, rhs| (lhs.expiry, &lhs.body).cmp(&(rhs.expiry, &rhs.body)));
    keys.truncate(num_keys_to_keep);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// The fixed "now" of the tests, in place of the mock time of the C++ tests.
    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(1)
    }

    fn key(body: &str, expiry: Time) -> TrustTokenVerificationKey {
        TrustTokenVerificationKey {
            body: body.to_string(),
            expiry,
        }
    }

    fn bodies(keys: &[TrustTokenVerificationKey]) -> Vec<&str> {
        keys.iter().map(|key| key.body.as_str()).collect()
    }

    #[test]
    fn empty_container() {
        let mut keys = Vec::new();
        retain_soonest_to_expire_trust_token_keys(&mut keys, 0, now());
        retain_soonest_to_expire_trust_token_keys(&mut keys, 57, now());
        assert!(keys.is_empty());
    }

    #[test]
    fn k_equals_zero() {
        let mut keys = vec![key("a", now() + TimeDelta::from_minutes(1))];
        // Even though the key's expiry is in the future, k = 0 removes it.
        retain_soonest_to_expire_trust_token_keys(&mut keys, 0, now());
        assert_eq!(keys.len(), 0);
    }

    #[test]
    fn simple() {
        let mut keys = vec![key("a", now() + TimeDelta::from_minutes(1))];
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        assert_eq!(keys.len(), 1);
        retain_soonest_to_expire_trust_token_keys(&mut keys, 30, now());
        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn expired_key() {
        let mut keys = vec![key("a", now() - TimeDelta::from_minutes(1))];
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        // The key has expired, so it is deleted.
        assert_eq!(keys.len(), 0);
    }

    #[test]
    fn just_barely_expired_key() {
        let mut keys = vec![key("a", now())];
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        // An expiry that is not in the future counts as expired.
        assert_eq!(keys.len(), 0);
    }

    #[test]
    fn prioritizes_sooner_to_expire() {
        let early_key = key("early", now() + TimeDelta::from_minutes(1));
        let late_key = key("late", now() + TimeDelta::from_minutes(2));
        let mut keys = vec![late_key.clone(), early_key.clone()];
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        assert_eq!(keys, vec![early_key]);
    }

    #[test]
    fn mix_of_past_and_future_keys() {
        let expired_key = key("expired", now() - TimeDelta::from_minutes(1));
        let early_key = key("early", now() + TimeDelta::from_minutes(1));
        let late_key = key("late", now() + TimeDelta::from_minutes(2));
        let mut keys = vec![late_key.clone(), early_key.clone(), expired_key];
        // Drops the expired key and keeps the two keys that have not expired.
        retain_soonest_to_expire_trust_token_keys(&mut keys, 3, now());
        assert_eq!(keys.len(), 2);
        assert!(keys.contains(&early_key));
        assert!(keys.contains(&late_key));
        // Drops the key with the latest expiry.
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        assert_eq!(keys, vec![early_key]);
    }

    #[test]
    fn breaks_ties_based_on_body() {
        let early_key = key("early", now() + TimeDelta::from_secs(45));
        let a_key = key("a", now() + TimeDelta::from_minutes(1));
        let b_key = key("b", now() + TimeDelta::from_minutes(1));
        let c_key = key("c", now() + TimeDelta::from_minutes(1));
        let mut keys = vec![c_key, a_key.clone(), b_key.clone(), early_key.clone()];
        // Keeps early_key, which expires first, and then a_key and b_key, the
        // two smallest bodies among the keys that expire one minute from now.
        retain_soonest_to_expire_trust_token_keys(&mut keys, 3, now());
        assert_eq!(keys.len(), 3);
        assert!(keys.contains(&a_key));
        assert!(keys.contains(&b_key));
        assert!(keys.contains(&early_key));
        // Breaking the tie on expiry keeps the earliest key.
        retain_soonest_to_expire_trust_token_keys(&mut keys, 1, now());
        assert_eq!(keys, vec![early_key]);
    }

    #[test]
    fn bodies_helper_reads_keys_in_order() {
        let keys = vec![key("x", now()), key("y", now())];
        assert_eq!(bodies(&keys), vec!["x", "y"]);
    }
}
