// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observes the changes of the profile attributes storage
//! (`ProfileAttributesStorageObserver`). Every method does nothing by default.

use std::path::Path;

/// The observer of the profile attributes. The profile names are UTF-16 in the
/// C++, so they are kept as `&[u16]`.
pub trait ProfileAttributesStorageObserver {
    /// A new profile was added to the cache. This is the first method that can
    /// observe a new profile being added.
    fn on_profile_added(&self, _profile_path: &Path) {}

    /// The profile is going to be removed from the cache soon.
    fn on_profile_will_be_removed(&self, _profile_path: &Path) {}

    /// The profile was removed from the cache. This is the first method that
    /// can observe the profile being removed.
    fn on_profile_was_removed(&self, _profile_path: &Path, _profile_name: &[u16]) {}

    fn on_profile_name_changed(&self, _profile_path: &Path, _old_profile_name: &[u16]) {}

    fn on_profile_auth_info_changed(&self, _profile_path: &Path) {}

    fn on_profile_avatar_changed(&self, _profile_path: &Path) {}

    fn on_profile_high_res_avatar_loaded(&self, _profile_path: &Path) {}

    fn on_profile_signin_required_changed(&self, _profile_path: &Path) {}

    fn on_profile_supervised_user_id_changed(&self, _profile_path: &Path) {}

    fn on_profile_is_omitted_changed(&self, _profile_path: &Path) {}

    fn on_profile_theme_colors_changed(&self, _profile_path: &Path) {}

    fn on_profile_hosted_domain_changed(&self, _profile_path: &Path) {}

    fn on_profile_is_managed_changed(&self, _profile_path: &Path) {}

    fn on_profile_user_management_acceptance_changed(&self, _profile_path: &Path) {}

    fn on_profile_management_enrollment_token_changed(&self, _profile_path: &Path) {}

    fn on_profile_management_id_changed(&self, _profile_path: &Path) {}

    fn on_profile_is_glic_eligible_changed(&self, _profile_path: &Path) {}

    fn on_profile_ai_subscription_tier_updated(&self, _profile_path: &Path, _tier: i32) {}

    fn on_profiles_order_changed(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;

    impl ProfileAttributesStorageObserver for Nothing {}

    #[test]
    fn default_methods_do_nothing() {
        let observer = Nothing;
        observer.on_profile_added(Path::new("/p"));
        observer.on_profile_was_removed(Path::new("/p"), &[0x41]);
        observer.on_profile_ai_subscription_tier_updated(Path::new("/p"), 2);
        observer.on_profiles_order_changed();
    }
}
