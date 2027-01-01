// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/readaloud/read_aloud_blocklist.{h,cc}`.

use chromium_base::feature::{Feature, FeatureList};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `kReadAloudBlockedDomains`, enabled by default.
pub const READ_ALOUD_BLOCKED_DOMAINS: Feature = Feature {
    name: "ReadAloudBlockedDomains",
    enabled_by_default: true,
};

/// The default blocked hosts, in the order of the C++ table. Each entry is
/// matched exactly, after `www.` or `m.` and a trailing dot are removed.
const DEFAULT_BLOCKED_DOMAINS: &[&str] = &[
    "account.live.com",
    "accounts.google.com",
    "amazon.com",
    "character.ai",
    "chatgpt.com",
    "contacts.google.com",
    "corp.google.com",
    "dailymotion.com",
    "docs.google.com",
    "drive.google.com",
    "duckduckgo.com",
    "facebook.com",
    "forms.office.com",
    "gds.google.com",
    "gemini.google.com",
    "grok.com",
    "instagram.com",
    "login.live.com",
    "login.microsoftonline.com",
    "mail.google.com",
    "maps.google.com",
    "messages.google.com",
    "myaccount.google.com",
    "myactivity.google.com",
    "notebooklm.google.com",
    "outlook.live.com",
    "pinterest.com",
    "search.brave.com",
    "studio.firebase.google.com",
    "takeout.google.com",
    "teams.microsoft.com",
    "temu.com",
    "tiktok.com",
    "translate.google.com",
    "twitch.tv",
    "twitter.com",
    "weather.com",
    "web.whatsapp.com",
    "x.com",
    "youtube.com",
];

/// `readaloud::ReadAloudBlocklist`. It has no state of its own, so the
/// singleton is a constant. The feature state is passed in, not global.
#[derive(Debug, Default)]
pub struct ReadAloudBlocklist;

static INSTANCE: ReadAloudBlocklist = ReadAloudBlocklist;

impl ReadAloudBlocklist {
    /// `ReadAloudBlocklist::GetInstance()`.
    pub fn get_instance() -> &'static ReadAloudBlocklist {
        &INSTANCE
    }

    /// `ReadAloudBlocklist::IsBlocked()`. `features` is the feature list that
    /// the C++ reads from the global `FeatureList`.
    pub fn is_blocked(&self, features: &FeatureList, url: &GURL) -> bool {
        if !features.is_enabled(&READ_ALOUD_BLOCKED_DOMAINS) {
            return false;
        }
        if !url.is_valid() {
            return false;
        }
        let origin = Origin::create(&Url::default(), url);
        if origin.opaque() {
            return false;
        }
        let Ok(mut host) = std::str::from_utf8(origin.host()) else {
            return false;
        };
        // Strips only "www." and "m." to match the server-side normalization,
        // without sweeping unrelated subdomains.
        if let Some(rest) = host.strip_suffix('.') {
            host = rest;
        }
        if let Some(rest) = host.strip_prefix("www.") {
            host = rest;
        } else if let Some(rest) = host.strip_prefix("m.") {
            host = rest;
        }
        DEFAULT_BLOCKED_DOMAINS.contains(&host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn blocked(url: &str) -> bool {
        ReadAloudBlocklist::get_instance().is_blocked(&FeatureList::default(), &gurl(url))
    }

    #[test]
    fn blocks_default_domains_and_stripped_prefixes() {
        let urls = [
            // 1P Google web apps and privacy-critical domains.
            "https://drive.google.com/corp/drive/mobile/my-drive?pli=1",
            "https://docs.google.com/document/d/123/edit",
            "https://mail.google.com/mail/u/0/#inbox",
            "https://accounts.google.com/signin",
            "https://gemini.google.com/app",
            // Blocked 3P domains and www./m. prefixes stripped for exact match.
            "https://chatgpt.com/c/12345",
            "https://teams.microsoft.com/v2/",
            "https://x.com/home",
            "https://m.youtube.com/watch?v=123",
            "https://www.youtube.com/watch?v=1",
            "https://m.twitter.com/home",
            "https://amazon.com/dp/B000",
            "https://www.amazon.com/dp/B000",
            // http://, uppercase, trailing-dot, and blob: URLs unwrapped via
            // url::Origin::Create().
            "http://youtube.com/watch?v=1",
            "https://DRIVE.GOOGLE.COM/my-drive",
            "https://drive.google.com./my-drive",
            "blob:https://drive.google.com/1234-5678",
        ];
        for url in urls {
            assert!(blocked(url), "{url} should be blocked");
        }
    }

    #[test]
    fn allows_non_blocked_and_invalid_urls() {
        let urls = [
            "https://blog.google/technology/ai/",
            "https://developers.google.com/",
            // Non-www/m subdomains and suffix-only lookalikes must not match.
            "https://aws.amazon.com/blogs/",
            "https://whatsapp.com/",
            "https://en.wikipedia.org/wiki/Cat",
            "https://box.com/",
            "https://notyoutube.com/",
            "not-a-valid-url",
            "",
        ];
        for url in urls {
            assert!(!blocked(url), "{url} should not be blocked");
        }
    }

    #[test]
    fn bypassed_when_feature_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&READ_ALOUD_BLOCKED_DOMAINS, false);
        assert!(!ReadAloudBlocklist::get_instance()
            .is_blocked(&features, &gurl("https://drive.google.com/my-drive")));
    }

    #[test]
    fn singleton_returns_same_instance() {
        assert!(std::ptr::eq(
            ReadAloudBlocklist::get_instance(),
            ReadAloudBlocklist::get_instance()
        ));
        assert!(blocked("https://mail.google.com/"));
    }
}
