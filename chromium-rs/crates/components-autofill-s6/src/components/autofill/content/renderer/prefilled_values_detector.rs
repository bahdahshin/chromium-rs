// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/content/renderer/prefilled_values_detector.h`
//! and `.cc`.
//!
//! The C++ keeps the placeholders in a `base::FixedFlatSet`, so
//! `KnownUsernamePlaceholders()` returns them sorted. This port sorts them the
//! same way, once, on first use. Inputs are UTF-8 strings, as the renderer
//! passes them.

use std::sync::OnceLock;

use chromium_base::strings::trim_ascii_whitespace;

/// The placeholders, in the order of the C++ source. They are sorted before use.
const PLACEHOLDERS: &[&str] = &[
    "___.___.___-__",
    "+1",
    "3~15个字符,中文字符7个以内",
    "benutzername",
    "client id",
    "codice titolare",
    "digite seu cpf ou e-mail",
    "ds logon username",
    "email",
    "email address",
    "email masih kosong",
    "email/手機號碼",
    "e-mail/username",
    "e-mail address",
    "enter username",
    "enter user name",
    "identifiant",
    "kullanıcı adı",
    "kunden-id",
    "login",
    "nick",
    "nom d'usuari",
    "nom utilisateur",
    "rut",
    "siret",
    "this is usually your email address",
    "tu dni",
    "uid/用戶名/email",
    "uporabnik...",
    "user/codice",
    "user id",
    "user name",
    "username",
    "username or email",
    "username or email:",
    "username/email",
    "usuario",
    "your email address",
    "ååååmmddxxxx",
    "아이디 or @이하 모두 입력",
    "Имя",
    "Имя (логин)",
    "Логин",
    "Логин...",
    "Логин (e-mail)",
    "שם משתמש",
    "כתובת דוא''ל",
    "اسم العضو",
    "اسم المستخدم",
    "الاسم",
    "نام کاربری",
    "メールアドレス",
    "อีเมล",
    "用户名",
    "用户名/email",
    "邮箱/手机",
    "帳號",
    "請輸入身份證字號",
    "请用微博帐号登录",
    "请输入手机号或邮箱",
    "请输入邮箱或手机号",
    "邮箱/手机/展位号",
];

/// `KnownUsernamePlaceholders()`: the placeholders, sorted like the C++ flat set.
pub fn known_username_placeholders() -> &'static [&'static str] {
    static SORTED: OnceLock<Vec<&'static str>> = OnceLock::new();
    SORTED.get_or_init(|| {
        let mut sorted = PLACEHOLDERS.to_vec();
        sorted.sort_unstable();
        sorted
    })
}

/// `PossiblePrefilledUsernameValue`: whether `username_value` is empty, looks
/// like an email address on `possible_email_domain` ("@example.com", ignoring
/// case and surrounding whitespace), or is one of the known placeholders.
pub fn possible_prefilled_username_value(
    username_value: &str,
    possible_email_domain: &str,
) -> bool {
    let normalized_username_value = trim_ascii_whitespace(username_value).to_ascii_lowercase();

    if normalized_username_value.is_empty() {
        return true;
    }

    // Check whether the prefilled value looks like "@example.com",
    // "@mail.example.com" or other strings matching the regex
    // "^@.*possible_email_domain$".
    if normalized_username_value.starts_with('@')
        && !possible_email_domain.is_empty()
        && normalized_username_value.ends_with(possible_email_domain)
    {
        return true;
    }

    known_username_placeholders()
        .binary_search(&normalized_username_value.as_str())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lower_case() {
        for entry in known_username_placeholders() {
            assert_eq!(*entry, entry.to_ascii_lowercase());
        }
    }

    #[test]
    fn whitespace() {
        assert!(possible_prefilled_username_value(" ", ""));
    }

    #[test]
    fn email_address() {
        assert!(possible_prefilled_username_value(
            "@example.com",
            "example.com"
        ));
        assert!(possible_prefilled_username_value(
            "@EXAMPLE.COM",
            "example.com"
        ));
        assert!(possible_prefilled_username_value(
            " @example.com",
            "example.com"
        ));
        assert!(possible_prefilled_username_value(
            "@mail.example.com",
            "example.com"
        ));
        assert!(!possible_prefilled_username_value(
            "user@example.com",
            "example.com"
        ));
        assert!(!possible_prefilled_username_value(
            "@example.com",
            "foo.com"
        ));
        assert!(!possible_prefilled_username_value("@example.com", ""));
        assert!(!possible_prefilled_username_value("@", "foo.com"));
        assert!(!possible_prefilled_username_value("@", ""));
    }
}
