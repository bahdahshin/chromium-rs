// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form_digest.h`
//! and `password_form_digest.cc`. No crate has the header, so the data type is
//! ported here.

use std::fmt;

use components_autofill_s8::form_data::FormData;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use crate::browser::password_form::{PasswordForm, Scheme};

/// `password_manager::PasswordFormDigest`: the scheme, signon realm and URL of a
/// form, which identify it for a lookup in the password store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordFormDigest {
    /// The scheme of the form.
    pub scheme: Scheme,
    /// The signon realm of the form.
    pub signon_realm: String,
    /// The URL of the form.
    pub url: GURL,
}

impl PasswordFormDigest {
    /// `PasswordFormDigest(scheme, signon_realm, url)`.
    pub fn new(scheme: Scheme, signon_realm: String, url: GURL) -> Self {
        Self {
            scheme,
            signon_realm,
            url,
        }
    }

    /// `explicit PasswordFormDigest(const PasswordForm& form)`.
    pub fn from_password_form(form: &PasswordForm) -> Self {
        Self {
            scheme: form.scheme,
            signon_realm: form.signon_realm.clone(),
            url: form.url.clone(),
        }
    }

    /// `explicit PasswordFormDigest(const autofill::FormData& form)`. The signon
    /// realm is the spec of the origin of the form URL, and the scheme is HTML.
    /// `deps` gives the URL functions that the origin needs.
    pub fn from_form_data<D: UrlFunctions>(deps: &D, form: &FormData) -> Self {
        // `GURL::DeprecatedGetOriginAsURL()` is the URL of the origin of the URL.
        let origin_url = Origin::create(deps, form.url()).get_url(deps);
        Self {
            scheme: Scheme::Html,
            signon_realm: String::from_utf8_lossy(origin_url.spec()).into_owned(),
            url: form.url().clone(),
        }
    }
}

/// `operator<<(std::ostream&, const PasswordFormDigest&)`, for the unit tests.
impl fmt::Display for PasswordFormDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PasswordFormDigest(scheme: {}, signon_realm: {}, url: {})",
            self.scheme, self.signon_realm, self.url
        )
    }
}
