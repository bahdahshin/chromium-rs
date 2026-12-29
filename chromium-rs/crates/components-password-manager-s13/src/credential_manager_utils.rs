// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credential_manager_utils.{h,cc}`.

use components_autofill_s6::components::password_manager::core::common::credential_manager_types::{
    CredentialInfo, CredentialType,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{PasswordForm, Scheme, Type};
use url_parse_s1::Url;
use url_s3::origin::Origin;

/// Creates a new PasswordForm object based on `info`, valid in the context of
/// `origin`. Returns `None` for `CredentialType::Empty`.
pub fn create_password_form_from_credential_info(
    info: &CredentialInfo,
    origin: &Origin,
) -> Option<PasswordForm> {
    if info.credential_type == CredentialType::Empty {
        return None;
    }
    let deps = Url::default();
    let url = origin.get_url(&deps);
    let host = String::from_utf8_lossy(origin.host()).into_owned();
    let federation_host = String::from_utf8_lossy(info.federation.host()).into_owned();
    let signon_realm = if info.credential_type == CredentialType::Password {
        String::from_utf8_lossy(url.spec()).into_owned()
    } else {
        format!("federation://{host}/{federation_host}")
    };
    Some(PasswordForm {
        icon_url: info.icon.clone(),
        display_name: info.name.clone().unwrap_or_default(),
        federation_origin: info.federation.clone(),
        url,
        password_value: PasswordString::new(info.password.clone().unwrap_or_default()),
        username_value: info.id.clone().unwrap_or_default(),
        scheme: Scheme::Html,
        r#type: Type::Api,
        signon_realm,
        ..PasswordForm::default()
    })
}

/// Creates a CredentialInfo object from `form`.
pub fn password_form_to_credential_info(form: &PasswordForm) -> CredentialInfo {
    let credential_type = if form.federation_origin.is_valid() {
        CredentialType::Federated
    } else {
        CredentialType::Password
    };
    CredentialInfo::new(
        credential_type,
        Some(form.username_value.clone()),
        Some(form.display_name.clone()),
        form.icon_url.clone(),
        Some(form.password_value.value()),
        form.federation_origin.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;
    use url_s2::gurl::GURL;
    use url_s3::scheme_host_port::SchemeHostPort;

    fn origin() -> Origin {
        Origin::create(&Url::default(), &gurl("https://example.test/"))
    }

    fn icon() -> GURL {
        gurl("https://fast-cdn.test/icon.png")
    }

    #[test]
    fn create_password_form_empty() {
        let info = CredentialInfo::default();
        // Empty CredentialInfo -> no form.
        assert_eq!(
            create_password_form_from_credential_info(&info, &origin()),
            None
        );
    }

    #[test]
    fn create_password_form_federation() {
        let info = CredentialInfo {
            credential_type: CredentialType::Federated,
            id: Some(utf16("id")),
            name: Some(utf16("name")),
            icon: icon(),
            password: None,
            federation: SchemeHostPort::from_gurl(
                &Url::default(),
                &gurl("https://federation.test/"),
            ),
        };
        let form = create_password_form_from_credential_info(&info, &origin())
            .expect("a federated credential gives a form");
        assert_eq!(form.r#type, Type::Api);
        assert_eq!(form.icon_url, info.icon);
        assert_eq!(form.display_name, utf16("name"));
        assert_eq!(form.url, origin().get_url(&Url::default()));
        assert_eq!(form.scheme, Scheme::Html);
        // Federated credentials have empty passwords, non-empty federation_origins,
        // and funky signon realms.
        assert_eq!(form.federation_origin, info.federation);
        assert_eq!(form.password_value.value(), Vec::<u16>::new());
        assert_eq!(
            form.signon_realm,
            "federation://example.test/federation.test"
        );
    }

    #[test]
    fn create_password_form_local() {
        let info = CredentialInfo {
            credential_type: CredentialType::Password,
            id: Some(utf16("id")),
            name: Some(utf16("name")),
            icon: icon(),
            password: Some(utf16("password")),
            federation: SchemeHostPort::default(),
        };
        let form = create_password_form_from_credential_info(&info, &origin())
            .expect("a local credential gives a form");
        assert_eq!(form.icon_url, info.icon);
        assert_eq!(form.display_name, utf16("name"));
        assert_eq!(form.url.spec(), origin().get_url(&Url::default()).spec());
        assert_eq!(form.scheme, Scheme::Html);
        // Local credentials have empty federation_origins, non-empty passwords, and
        // a signon realm that matches the origin.
        assert_eq!(form.federation_origin, SchemeHostPort::default());
        assert_eq!(form.password_value.value(), utf16("password"));
        assert_eq!(
            form.signon_realm.as_bytes(),
            origin().get_url(&Url::default()).spec()
        );
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }
}
