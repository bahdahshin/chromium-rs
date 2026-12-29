//! The part of `components/signin/public/identity_manager/account_info.h`
//! that the trusted vault code uses: the `CoreAccountInfo` data. `AccountInfo`
//! and its builder are not ported.

use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `CoreAccountInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreAccountInfo {
    pub account_id: CoreAccountId,
    pub gaia: GaiaId,
    /// Displaying the `email` in display fields can be restricted.
    pub email: String,
    pub is_under_advanced_protection: bool,
}

impl CoreAccountInfo {
    /// `CoreAccountInfo::IsEmpty`: true if the account id, the email and the
    /// gaia id are all empty. `is_under_advanced_protection` is not checked,
    /// as in the C++ code.
    pub fn is_empty(&self) -> bool {
        self.account_id.empty() && self.email.is_empty() && self.gaia.empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_ignores_advanced_protection() {
        let mut info = CoreAccountInfo::default();
        assert!(info.is_empty());
        // The C++ IsEmpty() does not look at is_under_advanced_protection.
        info.is_under_advanced_protection = true;
        assert!(info.is_empty());
        info.email = "user@example.com".to_string();
        assert!(!info.is_empty());
    }
}
