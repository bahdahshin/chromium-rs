// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The scheme registry from the top of `url/url_util.cc`, with the public
//! functions that read and change it (declared in `url/url_util.h`).
//!
//! The C++ registry is one global object. It is kept here the same way, in a
//! `Mutex`. Reading a list gives back a copy, because a guard cannot be
//! returned from these functions.
//!
//! [`ScopedSchemeRegistryForTests`] differs from the C++: the changes that it
//! allows are seen only by its own thread. Rust runs the tests of a crate on
//! several threads, and with one shared registry a test that parses a URL can
//! lock the registry before another test has added its scheme.

use crate::url_constants::{
    ABOUT_SCHEME, DATA_SCHEME, FILE_SCHEME, FILE_SYSTEM_SCHEME, FTP_SCHEME, HTTPS_SCHEME,
    HTTP_SCHEME, JAVASCRIPT_SCHEME, WSS_SCHEME, WS_SCHEME,
};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock, PoisonError};

/// How the authority part of a URL is laid out for a scheme. These match
/// the `SchemeType` values in `url/url_canon.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeType {
    /// "username:password@host:port". Network schemes such as http and https.
    WithHostPortAndUserInformation,
    /// "host:port", with no username or password.
    WithHostAndPort,
    /// "host", with no port.
    WithHost,
    /// No authority part at all, such as filesystem.
    WithoutAuthority,
}

/// Why a change to the registry was refused. The C++ code asserts in these
/// cases (DCHECK), so they are programming errors. Release builds of the C++
/// go on and change the list anyway. Here the change is not made and the
/// error is returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeRegistryError {
    /// The lists were read after the last change, so they cannot change now.
    AlreadyUsed,
    /// `lock_scheme_registries` was called, so the lists cannot change.
    Locked,
    /// The scheme name is empty.
    EmptyScheme,
    /// The scheme name has ASCII uppercase letters.
    NotLowercase,
    /// The scheme is already in the list.
    Duplicate,
    /// The predefined handler is empty.
    EmptyHandler,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SchemeWithType {
    scheme: String,
    scheme_type: SchemeType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SchemeWithHandler {
    scheme: String,
    handler: String,
}

/// The lists of schemes and their properties.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SchemeRegistry {
    standard_schemes: Vec<SchemeWithType>,
    referrer_schemes: Vec<SchemeWithType>,
    secure_schemes: Vec<String>,
    local_schemes: Vec<String>,
    no_access_schemes: Vec<String>,
    cors_enabled_schemes: Vec<String>,
    web_storage_schemes: Vec<String>,
    csp_bypassing_schemes: Vec<String>,
    empty_document_schemes: Vec<String>,
    predefined_handler_schemes: Vec<SchemeWithHandler>,
    allow_non_standard_schemes: bool,
}

impl Default for SchemeRegistry {
    /// The same lists the C++ `SchemeRegistry` has when it is built.
    fn default() -> Self {
        let with_type = |scheme: &str, scheme_type| SchemeWithType {
            scheme: scheme.to_owned(),
            scheme_type,
        };
        let strings = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect();
        Self {
            // Yes, file URLs can have a hostname, so file URLs count as
            // "standard". The host may be empty, which canonicalization
            // handles as a special case.
            standard_schemes: vec![
                with_type(HTTPS_SCHEME, SchemeType::WithHostPortAndUserInformation),
                with_type(HTTP_SCHEME, SchemeType::WithHostPortAndUserInformation),
                with_type(FILE_SCHEME, SchemeType::WithHost),
                with_type(FTP_SCHEME, SchemeType::WithHostPortAndUserInformation),
                // WebSocket secure.
                with_type(WSS_SCHEME, SchemeType::WithHostPortAndUserInformation),
                // WebSocket.
                with_type(WS_SCHEME, SchemeType::WithHostPortAndUserInformation),
                with_type(FILE_SYSTEM_SCHEME, SchemeType::WithoutAuthority),
            ],
            // Schemes allowed for referrers. Adding a non-standard scheme or
            // one with opaque origins could surprise the referrer logic.
            referrer_schemes: vec![
                with_type(HTTPS_SCHEME, SchemeType::WithHostPortAndUserInformation),
                with_type(HTTP_SCHEME, SchemeType::WithHostPortAndUserInformation),
            ],
            secure_schemes: strings(&[HTTPS_SCHEME, WSS_SCHEME, DATA_SCHEME, ABOUT_SCHEME]),
            local_schemes: strings(&[FILE_SCHEME]),
            no_access_schemes: strings(&[ABOUT_SCHEME, JAVASCRIPT_SCHEME, DATA_SCHEME]),
            cors_enabled_schemes: strings(&[HTTPS_SCHEME, HTTP_SCHEME, DATA_SCHEME]),
            web_storage_schemes: strings(&[
                HTTPS_SCHEME,
                HTTP_SCHEME,
                FILE_SCHEME,
                FTP_SCHEME,
                WSS_SCHEME,
                WS_SCHEME,
            ]),
            csp_bypassing_schemes: Vec::new(),
            empty_document_schemes: strings(&[ABOUT_SCHEME]),
            predefined_handler_schemes: Vec::new(),
            allow_non_standard_schemes: false,
        }
    }
}

/// The registry plus the two flags that guard it.
struct RegistryState {
    registry: SchemeRegistry,
    /// Set by `lock_scheme_registries`.
    locked: bool,
    /// Set when the lists are read. Reset only by the test scope.
    used: bool,
}

static STATE: OnceLock<Mutex<RegistryState>> = OnceLock::new();

thread_local! {
    /// The registries of the test scopes of this thread, the innermost last.
    static TEST_STATES: RefCell<Vec<RegistryState>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` on the registry of the innermost test scope of this thread, or on
/// the registry of the process when there is none.
fn with_state<R>(f: impl FnOnce(&mut RegistryState) -> R) -> R {
    TEST_STATES.with_borrow_mut(|states| {
        if let Some(state) = states.last_mut() {
            return f(state);
        }
        let mut state = STATE
            .get_or_init(|| {
                Mutex::new(RegistryState {
                    registry: SchemeRegistry::default(),
                    locked: false,
                    used: false,
                })
            })
            .lock()
            // A panic while the lock was held cannot leave the lists half-written
            // in a way that matters here, so the data is used as it is.
            .unwrap_or_else(PoisonError::into_inner);
        f(&mut state)
    })
}

/// Reads the registry. This marks it as used, so later changes are refused.
fn with_registry<R>(f: impl FnOnce(&SchemeRegistry) -> R) -> R {
    with_state(|state| {
        state.used = true;
        f(&state.registry)
    })
}

/// Checks the flags that apply before any change. The C++ checks `used`
/// first, then `locked`.
fn check_modification(state: &RegistryState) -> Result<(), SchemeRegistryError> {
    if state.used {
        return Err(SchemeRegistryError::AlreadyUsed);
    }
    if state.locked {
        return Err(SchemeRegistryError::Locked);
    }
    Ok(())
}

fn check_new_scheme(scheme: &str) -> Result<(), SchemeRegistryError> {
    if scheme.is_empty() {
        return Err(SchemeRegistryError::EmptyScheme);
    }
    if scheme.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(SchemeRegistryError::NotLowercase);
    }
    Ok(())
}

fn add_plain_scheme(
    new_scheme: &str,
    select: fn(&mut SchemeRegistry) -> &mut Vec<String>,
) -> Result<(), SchemeRegistryError> {
    with_state(|state| {
        check_modification(state)?;
        check_new_scheme(new_scheme)?;
        let list = select(&mut state.registry);
        if list.iter().any(|s| s == new_scheme) {
            return Err(SchemeRegistryError::Duplicate);
        }
        list.push(new_scheme.to_owned());
        Ok(())
    })
}

fn add_typed_scheme(
    new_scheme: &str,
    scheme_type: SchemeType,
    select: fn(&mut SchemeRegistry) -> &mut Vec<SchemeWithType>,
) -> Result<(), SchemeRegistryError> {
    with_state(|state| {
        check_modification(state)?;
        check_new_scheme(new_scheme)?;
        let list = select(&mut state.registry);
        if list.iter().any(|s| s.scheme == new_scheme) {
            return Err(SchemeRegistryError::Duplicate);
        }
        list.push(SchemeWithType {
            scheme: new_scheme.to_owned(),
            scheme_type,
        });
        Ok(())
    })
}

/// Returns the type of the scheme when it is in `schemes`. An empty or
/// missing scheme is never standard. Matching ignores ASCII case.
fn find_scheme_type(scheme: Option<&str>, schemes: &[SchemeWithType]) -> Option<SchemeType> {
    let scheme = scheme.filter(|s| !s.is_empty())?;
    schemes
        .iter()
        .find(|entry| scheme.eq_ignore_ascii_case(&entry.scheme))
        .map(|entry| entry.scheme_type)
}

/// Enables non-standard schemes for Android WebView. This is not thread-safe.
pub fn enable_non_standard_schemes_for_android_web_view() -> Result<(), SchemeRegistryError> {
    with_state(|state| {
        check_modification(state)?;
        state.registry.allow_non_standard_schemes = true;
        Ok(())
    })
}

/// True when non-standard schemes are allowed (see the function above).
pub fn allow_non_standard_schemes_for_android_web_view() -> bool {
    with_registry(|r| r.allow_non_standard_schemes)
}

/// Adds a scheme with the "standard" URL layout.
pub fn add_standard_scheme(
    new_scheme: &str,
    scheme_type: SchemeType,
) -> Result<(), SchemeRegistryError> {
    add_typed_scheme(new_scheme, scheme_type, |r| &mut r.standard_schemes)
}

/// The names of all standard schemes, in the order they were added.
pub fn get_standard_schemes() -> Vec<String> {
    with_registry(|r| {
        r.standard_schemes
            .iter()
            .map(|s| s.scheme.clone())
            .collect()
    })
}

/// Adds a scheme that referrers may use.
pub fn add_referrer_scheme(
    new_scheme: &str,
    scheme_type: SchemeType,
) -> Result<(), SchemeRegistryError> {
    add_typed_scheme(new_scheme, scheme_type, |r| &mut r.referrer_schemes)
}

/// Adds a scheme that does not trigger mixed content warnings.
pub fn add_secure_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.secure_schemes)
}

pub fn get_secure_schemes() -> Vec<String> {
    with_registry(|r| r.secure_schemes.clone())
}

/// Adds a scheme that acts like file URLs for access rules.
pub fn add_local_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.local_schemes)
}

pub fn get_local_schemes() -> Vec<String> {
    with_registry(|r| r.local_schemes.clone())
}

/// Adds a scheme whose pages cannot access pages of other schemes.
pub fn add_no_access_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.no_access_schemes)
}

pub fn get_no_access_schemes() -> Vec<String> {
    with_registry(|r| r.no_access_schemes.clone())
}

/// Adds a scheme that can be sent CORS requests.
pub fn add_cors_enabled_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.cors_enabled_schemes)
}

pub fn get_cors_enabled_schemes() -> Vec<String> {
    with_registry(|r| r.cors_enabled_schemes.clone())
}

/// Adds a scheme that web content can use for storage.
pub fn add_web_storage_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.web_storage_schemes)
}

pub fn get_web_storage_schemes() -> Vec<String> {
    with_registry(|r| r.web_storage_schemes.clone())
}

/// Adds a scheme that can bypass Content-Security-Policy checks.
pub fn add_csp_bypassing_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.csp_bypassing_schemes)
}

pub fn get_csp_bypassing_schemes() -> Vec<String> {
    with_registry(|r| r.csp_bypassing_schemes.clone())
}

/// Adds a scheme whose documents are empty and can commit synchronously.
pub fn add_empty_document_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    add_plain_scheme(new_scheme, |r| &mut r.empty_document_schemes)
}

pub fn get_empty_document_schemes() -> Vec<String> {
    with_registry(|r| r.empty_document_schemes.clone())
}

/// Adds a scheme with a default protocol handler. The handler must already be
/// normalized as the Custom Handler specification describes.
pub fn add_predefined_handler_scheme(
    new_scheme: &str,
    handler: &str,
) -> Result<(), SchemeRegistryError> {
    with_state(|state| {
        check_modification(state)?;
        if new_scheme.is_empty() {
            return Err(SchemeRegistryError::EmptyScheme);
        }
        if handler.is_empty() {
            return Err(SchemeRegistryError::EmptyHandler);
        }
        check_new_scheme(new_scheme)?;
        let list = &mut state.registry.predefined_handler_schemes;
        if list.iter().any(|s| s.scheme == new_scheme) {
            return Err(SchemeRegistryError::Duplicate);
        }
        list.push(SchemeWithHandler {
            scheme: new_scheme.to_owned(),
            handler: handler.to_owned(),
        });
        Ok(())
    })
}

/// The `(scheme, handler)` pairs, in the order they were added.
pub fn get_predefined_handler_schemes() -> Vec<(String, String)> {
    with_registry(|r| {
        r.predefined_handler_schemes
            .iter()
            .map(|s| (s.scheme.clone(), s.handler.clone()))
            .collect()
    })
}

/// Stops later changes to the lists. Call this once the schemes are set up.
pub fn lock_scheme_registries() {
    with_state(|state| state.locked = true);
}

/// Resets all lists to their defaults. Tests only, and only when nothing has
/// read or locked the lists. Use `ScopedSchemeRegistryForTests` otherwise.
pub fn clear_schemes_for_tests() -> Result<(), SchemeRegistryError> {
    with_state(|state| {
        check_modification(state)?;
        state.registry = SchemeRegistry::default();
        Ok(())
    })
}

/// True for a scheme that is in the standard list. An empty or missing scheme
/// is false. Matching ignores ASCII case.
pub fn is_standard(scheme: Option<&str>) -> bool {
    with_registry(|r| find_scheme_type(scheme, &r.standard_schemes).is_some())
}

/// Same as `is_standard`, for a scheme that is always present.
pub fn is_standard_scheme(scheme: &str) -> bool {
    is_standard(Some(scheme))
}

/// Returns the layout type when the scheme is standard.
pub fn get_standard_scheme_type(scheme: Option<&str>) -> Option<SchemeType> {
    with_registry(|r| find_scheme_type(scheme, &r.standard_schemes))
}

/// True when the scheme is in the referrer list.
pub fn is_referrer_scheme(scheme: Option<&str>) -> bool {
    with_registry(|r| find_scheme_type(scheme, &r.referrer_schemes).is_some())
}

/// True for a non-standard scheme when non-standard schemes are allowed.
/// Used for the Android WebView rule.
pub fn is_android_web_view_hack_enabled_scheme(scheme: &str) -> bool {
    allow_non_standard_schemes_for_android_web_view() && !is_standard_scheme(scheme)
}

/// Gives this thread its own copy of the registry, which can be changed until
/// this value is dropped. The C++ `ScopedSchemeRegistryForTests` changes the
/// registry of the process and puts it back.
pub struct ScopedSchemeRegistryForTests {
    /// The scope belongs to the thread that made it.
    _not_send: PhantomData<Rc<()>>,
}

impl ScopedSchemeRegistryForTests {
    pub fn new() -> Self {
        let registry = with_state(|state| state.registry.clone());
        TEST_STATES.with_borrow_mut(|states| {
            states.push(RegistryState {
                registry,
                locked: false,
                used: false,
            });
        });
        Self {
            _not_send: PhantomData,
        }
    }
}

impl Default for ScopedSchemeRegistryForTests {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedSchemeRegistryForTests {
    fn drop(&mut self) {
        TEST_STATES.with_borrow_mut(|states| states.pop());
        with_state(|state| {
            state.used = true;
            state.locked = true;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ScopedSchemeRegistryForTests {
        ScopedSchemeRegistryForTests::new()
    }

    #[test]
    fn a_scope_is_not_seen_by_other_threads() {
        let _f = fixture();
        std::thread::spawn(|| {
            // Marks the registry of the process as used.
            assert!(is_standard(Some("http")));
        })
        .join()
        .expect("the thread ends");
        assert_eq!(Ok(()), add_standard_scheme("foo", SchemeType::WithHost));
        assert!(is_standard(Some("foo")));
        std::thread::spawn(|| assert!(!is_standard(Some("foo"))))
            .join()
            .expect("the thread ends");
    }

    #[test]
    fn changes_are_refused_after_a_scope() {
        {
            let _f = fixture();
            assert_eq!(Ok(()), add_secure_scheme("foo"));
        }
        assert_eq!(
            Err(SchemeRegistryError::AlreadyUsed),
            add_secure_scheme("foo")
        );
        assert!(!get_secure_schemes().contains(&"foo".to_owned()));
    }

    #[test]
    fn is_standard_checks_the_default_list() {
        let _f = fixture();
        assert!(is_standard(Some("http")));
        assert!(is_standard(Some("HTTP")));
        assert!(!is_standard(Some("foo")));
        assert!(!is_standard(None));
        assert!(!is_standard(Some("")));
    }

    #[test]
    fn is_referrer_scheme_checks_the_default_list() {
        let _f = fixture();
        assert!(is_referrer_scheme(Some("http")));
        assert!(!is_referrer_scheme(Some("foo")));
    }

    #[test]
    fn add_referrer_scheme_is_visible_until_scope_ends() {
        assert!(!is_referrer_scheme(Some("foo")));
        {
            let _scope = ScopedSchemeRegistryForTests::new();
            assert_eq!(Ok(()), add_referrer_scheme("foo", SchemeType::WithHost));
            assert!(is_referrer_scheme(Some("foo")));
        }
        assert!(!is_referrer_scheme(Some("foo")));
    }

    #[test]
    fn get_standard_scheme_type_returns_the_layout() {
        let _f = fixture();
        assert_eq!(
            Some(SchemeType::WithHostPortAndUserInformation),
            get_standard_scheme_type(Some("http"))
        );
        assert_eq!(
            Some(SchemeType::WithoutAuthority),
            get_standard_scheme_type(Some("filesystem"))
        );
        assert_eq!(None, get_standard_scheme_type(Some("foo")));
    }

    #[test]
    fn get_standard_schemes_lists_added_schemes_last() {
        let _f = fixture();
        assert_eq!(
            Ok(()),
            add_standard_scheme("foo", SchemeType::WithoutAuthority)
        );
        assert_eq!(
            vec![
                "https",
                "http",
                "file",
                "ftp",
                "wss",
                "ws",
                "filesystem",
                "foo",
            ],
            get_standard_schemes()
        );
    }

    #[test]
    fn modifications_are_refused_after_a_read() {
        let _scope = ScopedSchemeRegistryForTests::new();
        assert!(is_standard(Some("http")));
        assert_eq!(
            Err(SchemeRegistryError::AlreadyUsed),
            add_secure_scheme("foo")
        );
    }

    #[test]
    fn modifications_are_refused_after_lock() {
        let _scope = ScopedSchemeRegistryForTests::new();
        lock_scheme_registries();
        assert_eq!(Err(SchemeRegistryError::Locked), add_local_scheme("foo"));
    }

    #[test]
    fn duplicates_and_bad_names_are_refused() {
        let _f = fixture();
        assert_eq!(
            Err(SchemeRegistryError::Duplicate),
            add_secure_scheme("https")
        );
        assert_eq!(
            Err(SchemeRegistryError::NotLowercase),
            add_secure_scheme("Foo")
        );
        assert_eq!(Err(SchemeRegistryError::EmptyScheme), add_secure_scheme(""));
        assert_eq!(
            Err(SchemeRegistryError::EmptyHandler),
            add_predefined_handler_scheme("mailto", "")
        );
    }

    #[test]
    fn predefined_handlers_are_kept_in_order() {
        let _f = fixture();
        assert_eq!(
            Ok(()),
            add_predefined_handler_scheme("web+a", "https://a/%s")
        );
        assert_eq!(
            vec![("web+a".to_owned(), "https://a/%s".to_owned())],
            get_predefined_handler_schemes()
        );
    }

    #[test]
    fn android_webview_rule_needs_the_flag() {
        let _f = fixture();
        // Enabling must come before any read, because a read marks the lists
        // as used and then they cannot change.
        assert_eq!(Ok(()), enable_non_standard_schemes_for_android_web_view());
        assert!(is_android_web_view_hack_enabled_scheme("foo"));
        assert!(!is_android_web_view_hack_enabled_scheme("http"));
    }
}
