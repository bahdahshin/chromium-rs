// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_options.h` and `cookie_options.cc`: how a request may use
//! cookies.
//!
//! The C++ accessors `set_*`, `*()` and `unset_*` are the public fields here.

/// `SameSiteCookieContext::ContextType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextType {
    #[default]
    CrossSite = 0,
    SameSiteLaxMethodUnsafe = 1,
    SameSiteLax = 2,
    SameSiteStrict = 3,
}

/// `ContextDowngradeType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextDowngradeType {
    #[default]
    NoDowngrade = 0,
    StrictToLax = 1,
    StrictToCross = 2,
    LaxToCross = 3,
}

/// `ContextRedirectTypeBug1221316`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextRedirectTypeBug1221316 {
    #[default]
    Unset = 0,
    NoRedirect = 1,
    CrossSiteRedirect = 2,
    PartialSameSiteRedirect = 3,
    AllSameSiteRedirect = 4,
}

/// `HttpMethod`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HttpMethod {
    #[default]
    Unset = -1,
    Unknown = 0,
    Get = 1,
    Head = 2,
    Post = 3,
    Put = 4,
    Delete = 5,
    Connect = 6,
    Options = 7,
    Trace = 8,
    Patch = 9,
}

/// `SameSiteCookieContext::ContextMetadata`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextMetadata {
    pub cross_site_redirect_downgrade: ContextDowngradeType,
    pub has_null_initiator: bool,
    pub redirect_type_bug_1221316: ContextRedirectTypeBug1221316,
}

/// `CookieOptions::SameSiteCookieContext`. The C++ keeps the fields private and
/// reads them through accessors, which are the public fields here.
#[derive(Clone, Copy, Debug, Default)]
pub struct SameSiteCookieContext {
    pub context: ContextType,
    pub schemeful_context: ContextType,
    pub metadata: ContextMetadata,
    pub schemeful_metadata: ContextMetadata,
}

impl SameSiteCookieContext {
    /// `SameSiteCookieContext(ContextType)`: the same type for both contexts.
    pub fn from_context(same_site_context: ContextType) -> Self {
        Self::from_contexts(same_site_context, same_site_context)
    }

    /// `SameSiteCookieContext(ContextType, ContextType)`.
    pub fn from_contexts(
        same_site_context: ContextType,
        schemeful_same_site_context: ContextType,
    ) -> Self {
        Self::new(
            same_site_context,
            schemeful_same_site_context,
            ContextMetadata::default(),
            ContextMetadata::default(),
        )
    }

    /// `SameSiteCookieContext(ContextType, ContextType, ContextMetadata, ContextMetadata)`.
    /// The C++ DCHECKs that `schemeful_context <= context`; that check is not
    /// ported, since it is only on in debug builds of the C++.
    pub fn new(
        context: ContextType,
        schemeful_context: ContextType,
        metadata: ContextMetadata,
        schemeful_metadata: ContextMetadata,
    ) -> Self {
        Self {
            context,
            schemeful_context,
            metadata,
            schemeful_metadata,
        }
    }

    /// `MakeInclusive`: strict, so every cookie is included.
    pub fn make_inclusive() -> Self {
        Self::from_contexts(ContextType::SameSiteStrict, ContextType::SameSiteStrict)
    }

    /// `MakeInclusiveForSet`.
    pub fn make_inclusive_for_set() -> Self {
        Self::from_contexts(ContextType::SameSiteLax, ContextType::SameSiteLax)
    }

    /// `GetContextForCookieInclusion`: the schemeful context.
    pub fn get_context_for_cookie_inclusion(&self) -> ContextType {
        self.schemeful_context
    }

    /// `GetMetadataForCurrentSchemefulMode`: the schemeful metadata.
    pub fn get_metadata_for_current_schemeful_mode(&self) -> &ContextMetadata {
        &self.schemeful_metadata
    }

    /// `SetContextTypesForTesting`.
    pub fn set_context_types_for_testing(
        &mut self,
        context_type: ContextType,
        schemeful_context_type: ContextType,
    ) {
        self.context = context_type;
        self.schemeful_context = schemeful_context_type;
    }

    /// `CompleteEquivalenceForTesting`: the same types and the same metadata.
    pub fn complete_equivalence_for_testing(&self, other: &Self) -> bool {
        self == other
            && self.metadata == other.metadata
            && self.schemeful_metadata == other.schemeful_metadata
    }
}

/// `operator==`: compares only the two context types, as the C++ does.
impl PartialEq for SameSiteCookieContext {
    fn eq(&self, other: &Self) -> bool {
        self.context == other.context && self.schemeful_context == other.schemeful_context
    }
}

impl Eq for SameSiteCookieContext {}

/// `net::CookieOptions`.
#[derive(Clone, Copy, Debug)]
pub struct CookieOptions {
    pub exclude_httponly: bool,
    pub same_site_cookie_context: SameSiteCookieContext,
    pub update_access_time: bool,
    pub return_excluded_cookies: bool,
}

impl CookieOptions {
    /// `MakeAllInclusive`: includes HttpOnly cookies, all same-site contexts,
    /// and does not update access times.
    pub fn make_all_inclusive() -> Self {
        Self {
            exclude_httponly: false,
            same_site_cookie_context: SameSiteCookieContext::make_inclusive(),
            update_access_time: false,
            ..Self::default()
        }
    }
}

impl Default for CookieOptions {
    fn default() -> Self {
        Self {
            exclude_httponly: true,
            same_site_cookie_context: SameSiteCookieContext::default(),
            update_access_time: true,
            return_excluded_cookies: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `PrintTo` of `SameSiteCookieContext::ContextMetadata`, which the C++ test
    /// compares as text.
    fn print_metadata(metadata: &ContextMetadata) -> String {
        format!(
            "{{ cross_site_redirect_downgrade: {}, redirect_type_bug_1221316: {} }}",
            metadata.cross_site_redirect_downgrade as i32,
            metadata.redirect_type_bug_1221316 as i32
        )
    }

    /// `PrintTo` of `SameSiteCookieContext`, which the C++ test compares as text.
    fn print_same_site_cookie_context(context: &SameSiteCookieContext) -> String {
        format!(
            "{{ context: {}, schemeful_context: {}, metadata: {}, schemeful_metadata: {} }}",
            context.context as i32,
            context.schemeful_context as i32,
            print_metadata(&context.metadata),
            print_metadata(&context.schemeful_metadata)
        )
    }

    /// `CookieOptionsTest.SameSiteCookieContextType`.
    #[test]
    fn same_site_cookie_context_type() {
        assert_eq!(0, ContextType::CrossSite as i32);
        assert_eq!(1, ContextType::SameSiteLaxMethodUnsafe as i32);
        assert_eq!(2, ContextType::SameSiteLax as i32);
        assert_eq!(3, ContextType::SameSiteStrict as i32);
    }

    /// `CookieOptionsTest.SameSiteCookieContext`.
    #[test]
    fn same_site_cookie_context() {
        let cross_cross = SameSiteCookieContext::from_context(ContextType::CrossSite);
        let lax_lax = SameSiteCookieContext::from_context(ContextType::SameSiteLax);
        let strict_strict = SameSiteCookieContext::from_context(ContextType::SameSiteStrict);
        let strict_cross = SameSiteCookieContext::from_contexts(
            ContextType::SameSiteStrict,
            ContextType::CrossSite,
        );
        let strict_lax = SameSiteCookieContext::from_contexts(
            ContextType::SameSiteStrict,
            ContextType::SameSiteLax,
        );
        let lax_cross =
            SameSiteCookieContext::from_contexts(ContextType::SameSiteLax, ContextType::CrossSite);
        let metadata1 = ContextMetadata {
            cross_site_redirect_downgrade: ContextDowngradeType::StrictToLax,
            redirect_type_bug_1221316: ContextRedirectTypeBug1221316::PartialSameSiteRedirect,
            ..ContextMetadata::default()
        };
        let metadata2 = metadata1;
        let context_with_metadata = SameSiteCookieContext::new(
            ContextType::SameSiteStrict,
            ContextType::SameSiteStrict,
            metadata1,
            metadata2,
        );
        let default_metadata = "{ cross_site_redirect_downgrade: 0, redirect_type_bug_1221316: 0 }";
        assert_eq!(
            format!(
                "{{ context: 0, schemeful_context: 0, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&cross_cross)
        );
        assert_eq!(
            format!(
                "{{ context: 2, schemeful_context: 2, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&lax_lax)
        );
        assert_eq!(
            format!(
                "{{ context: 3, schemeful_context: 3, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&strict_strict)
        );
        assert_eq!(
            format!(
                "{{ context: 3, schemeful_context: 0, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&strict_cross)
        );
        assert_eq!(
            format!(
                "{{ context: 3, schemeful_context: 2, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&strict_lax)
        );
        assert_eq!(
            format!(
                "{{ context: 2, schemeful_context: 0, metadata: {default_metadata}, schemeful_metadata: {default_metadata} }}"
            ),
            print_same_site_cookie_context(&lax_cross)
        );
        assert_eq!(
            "{ context: 3, schemeful_context: 3, metadata: { cross_site_redirect_downgrade: 1, redirect_type_bug_1221316: 3 }, schemeful_metadata: { cross_site_redirect_downgrade: 1, redirect_type_bug_1221316: 3 } }",
            print_same_site_cookie_context(&context_with_metadata)
        );
    }

    /// `SameSiteCookieContext` compares only the two context types. The
    /// accessors `make_inclusive` and `make_all_inclusive` match the C++ values.
    #[test]
    fn equality_and_inclusive_contexts() {
        let strict = SameSiteCookieContext::make_inclusive();
        assert_eq!(
            strict,
            SameSiteCookieContext::from_context(ContextType::SameSiteStrict)
        );
        assert_eq!(
            SameSiteCookieContext::make_inclusive_for_set(),
            SameSiteCookieContext::from_context(ContextType::SameSiteLax)
        );
        assert_eq!(
            ContextType::SameSiteLax,
            SameSiteCookieContext::make_inclusive_for_set().get_context_for_cookie_inclusion()
        );
        let options = CookieOptions::make_all_inclusive();
        assert!(!options.exclude_httponly);
        assert!(!options.update_access_time);
        assert!(!options.return_excluded_cookies);
        assert_eq!(options.same_site_cookie_context, strict);
        assert!(strict.complete_equivalence_for_testing(&strict));
    }
}
