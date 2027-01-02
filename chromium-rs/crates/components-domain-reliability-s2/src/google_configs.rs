// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/google_configs.{h,cc}.
//!
//! The table of Google origins is sorted by hostname, as the C++ table is
//! after its compile-time sort. Lookups are binary searches.

use components_domain_reliability_s1::config::Config;
use net_base_s1::url_util::get_superdomain;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s3::origin::Origin;

/// `GoogleConfigParams`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoogleConfigParams {
    /// Whether the config includes subdomains.
    pub include_subdomains: bool,
    /// If true, prepend a collector URL within https://|hostname|/.
    pub include_origin_specific_collector: bool,
    /// If true, also add a config for www.|hostname|.
    ///
    /// `include_subdomains` is false in the extra config, but
    /// `include_origin_specific_collector` is respected, and uses the www
    /// subdomain as the origin for the collector.
    pub duplicate_for_www: bool,
}

/// `GetRawGoogleConfigs()`, sorted by hostname. Each entry is a hostname and
/// its parameters.
const GOOGLE_CONFIG_TABLE: &[(&str, GoogleConfigParams)] = &[
    (
        "2mdn.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "accounts.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "ad.doubleclick.net",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "adgoogle.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admeld.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.biz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.co.in",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.co.kr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.co.nz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.co.uk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.co.za",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com.br",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com.es",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com.fr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com.mx",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.com.pt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.de",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.dk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.es",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.fi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.fr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.gr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.hk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.ie",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.in",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.it",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.kr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.mobi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.no",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.ph",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.pt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.sg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.tw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.us",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "admob.vn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "adwhirl.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ampproject.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ampproject.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ampproject.org",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "android.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "apis.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "app.google.stackdriver.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "b.mail.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "cdn.ampproject.org",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "chatenabled.mail.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "chromecast.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "chromeexperiments.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "chromestatus.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "chromium.org",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "clients6.google.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "cloudendpointsapis.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "dartmotif.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "dartsearch.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ddm.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "doubleclick.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "doubleclick.ne.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "doubleclick.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "doubleclickusercontent.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "drive.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "fls.doubleclick.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "g.co",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "g.doubleclick.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ggpht.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "gmail.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "gmail.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "gmodules.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "goo.gl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google-syndication.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.ac",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ad",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ae",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.af",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ag",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.al",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.am",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.as",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.at",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.az",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ba",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.be",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bf",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bj",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bs",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.bt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.by",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ca",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cat",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.cc",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cd",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cf",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ch",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ci",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ao",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.bw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ck",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.cr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.hu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.id",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.il",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.im",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.in",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.je",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ke",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.kr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ls",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ma",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.mz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.nz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.th",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.tz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ug",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.uk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.uz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.ve",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.vi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.za",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.zm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.co.zw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "google.com.af",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ag",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ai",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ar",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.au",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.bd",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.bh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.bn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.bo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.br",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.by",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.bz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.cn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.co",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.cu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.cy",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.do",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ec",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.eg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.et",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.fj",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ge",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.gh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.gi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.gr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.gt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.hk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.iq",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.jm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.jo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.kh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.kw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.lb",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ly",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.mm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.mt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.mx",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.my",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.na",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.nf",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ng",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ni",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.np",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.nr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.om",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pe",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ph",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.pr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.py",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.qa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ru",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.sa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.sb",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.sg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.sl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.sv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.tj",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.tn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.tr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.tw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ua",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.uy",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.vc",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.ve",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.com.vn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.cz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.de",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.dj",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.dk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.dm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.dz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ee",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.es",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.fi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.fm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.fr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ga",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ge",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.gy",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.hk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.hn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.hr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ht",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.hu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ie",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.im",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.info",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.iq",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ir",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.is",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.it",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.it.ao",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.je",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.jo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.jobs",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.kg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ki",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.kz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.la",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.li",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.lk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.lt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.lu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.lv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.md",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.me",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ml",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ms",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.mw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ne",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ne.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.ng",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.nl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.no",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.nr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.nu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.off.ai",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.org",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.pk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.pl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.pn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ps",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.pt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ro",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.rs",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ru",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.rw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sc",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.se",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.si",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.so",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.sr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.st",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.stackdriver.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "google.td",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.to",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.tt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.us",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.uz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.vg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.vu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "google.ws",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "googleadservices.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleadsserving.cn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlealumni.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleapis.cn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleapis.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleapps.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlecbs.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlecode.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlecommerce.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googledrive.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleenterprise.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlefiber.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlefiber.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlegoro.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlehosted.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlepayments.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlesource.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlesyndication.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googletagmanager.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googletagservices.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googleusercontent.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "googlezip.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "gstatic.cn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "gstatic.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "gvt3.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "gvt9.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "l.google.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: true,
            duplicate_for_www: true,
        },
    ),
    (
        "mail-attachment.googleusercontent.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "mail.google.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "picasa.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "recaptcha.net",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "redirector.googlevideo.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "stackdriver.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "usercontent.google.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "waze.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "withgoogle.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "www.gmail.com",
        GoogleConfigParams {
            include_subdomains: false,
            include_origin_specific_collector: true,
            duplicate_for_www: false,
        },
    ),
    (
        "youtu.be",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube-3rd-party.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube-nocookie.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ae",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.al",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.am",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.at",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.az",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ba",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.be",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.bg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.bh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.bo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ca",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.cat",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ch",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.cl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.ae",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.at",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.hu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.id",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.il",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.in",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.ke",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.kr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.ma",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.nz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.th",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.ug",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.uk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.ve",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.co.za",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ar",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.au",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.az",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.bh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.bo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.br",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.by",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.co",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.do",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ee",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.eg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.es",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.gh",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.gr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.gt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.hk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.hr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.jm",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.jo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.kw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.lb",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.lv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.mk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.mt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.mx",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.my",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ng",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.om",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.pe",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ph",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.pk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.pt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.qa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ro",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.sa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.sg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.tn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.tr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.tw",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ua",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.uy",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.com.ve",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.cz",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.de",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.dk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ee",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.es",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.fi",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.fr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ge",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.gr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.gt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.hk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.hr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.hu",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ie",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.in",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.is",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.it",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.jo",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.jp",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.kr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.lk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.lt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.lv",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ma",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.md",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.me",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.mk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.mx",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.my",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ng",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.nl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.no",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.pe",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ph",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.pk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.pl",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.pr",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.pt",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.qa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ro",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.rs",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ru",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.sa",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.se",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.sg",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.si",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.sk",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.sn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.tn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ua",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.ug",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.uy",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtube.vn",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtubeeducation.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "youtubemobilesupport.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
    (
        "ytimg.com",
        GoogleConfigParams {
            include_subdomains: true,
            include_origin_specific_collector: false,
            duplicate_for_www: false,
        },
    ),
];

/// `kGoogleStandardCollectors`.
const GOOGLE_STANDARD_COLLECTORS: [&str; 8] = [
    "https://beacons.gcp.gvt2.com/domainreliability/upload",
    "https://beacons.gvt2.com/domainreliability/upload",
    "https://beacons2.gvt2.com/domainreliability/upload",
    "https://beacons3.gvt2.com/domainreliability/upload",
    "https://beacons4.gvt2.com/domainreliability/upload",
    "https://beacons5.gvt2.com/domainreliability/upload",
    "https://beacons5.gvt3.com/domainreliability/upload",
    "https://clients2.google.com/domainreliability/upload",
];

/// `kGoogleOriginSpecificCollectorPathString`.
const GOOGLE_ORIGIN_SPECIFIC_COLLECTOR_PATH_STRING: &str = "/domainreliability/upload";

/// `FindGoogleConfig`: the parameters of `hostname`, if it is in the table.
fn find_google_config(hostname: &str) -> Option<&'static GoogleConfigParams> {
    GOOGLE_CONFIG_TABLE
        .binary_search_by(|entry| entry.0.cmp(hostname))
        .ok()
        .and_then(|index| GOOGLE_CONFIG_TABLE.get(index))
        .map(|entry| &entry.1)
}

/// `CreateGoogleConfig`. `is_www` makes the config for the www subdomain.
///
/// # Panics
///
/// Panics if `is_www` is set and `params.duplicate_for_www` is not, as the
/// C++ `CHECK` does.
fn create_google_config(hostname: &str, params: &GoogleConfigParams, is_www: bool) -> Config {
    assert!(params.duplicate_for_www || !is_www);

    let include_subdomains = params.include_subdomains && !is_www;
    let www_prefix = if is_www { "www." } else { "" };
    let deps = Url::default();
    let url = url_parse_s1::gurl(&format!("https://{www_prefix}{hostname}/"));

    let mut collectors = Vec::new();
    if params.include_origin_specific_collector {
        let mut replacements = Replacements::<u8>::default();
        replacements.set_path_str(GOOGLE_ORIGIN_SPECIFIC_COLLECTOR_PATH_STRING.as_bytes());
        collectors.push(url.replace_components(&deps, &replacements));
    }
    for collector in GOOGLE_STANDARD_COLLECTORS {
        collectors.push(url_parse_s1::gurl(collector));
    }

    Config {
        origin: Origin::create(&deps, &url),
        include_subdomains,
        collectors,
        success_sample_rate: 0.05,
        failure_sample_rate: 1.00,
        path_prefixes: Vec::new(),
    }
}

/// `MaybeGetGoogleConfig`: a Google config that applies to `hostname`, or
/// `None`.
///
/// An exact match is preferred over a superdomain match. An exact match occurs
/// if `hostname` is in the table, or if `hostname` begins with "www." and the
/// rest is in the table with `duplicate_for_www` set. A superdomain match
/// occurs if removing the first label of `hostname` gives a table entry with
/// `include_subdomains` set.
pub fn maybe_get_google_config(hostname: &str) -> Option<Config> {
    let is_www_subdomain = hostname.starts_with("www.");

    if let Some(params) = find_google_config(hostname) {
        return Some(create_google_config(hostname, params, false));
    }
    let hostname_parent = get_superdomain(hostname);
    if let Some(params) = find_google_config(&hostname_parent) {
        if is_www_subdomain && params.duplicate_for_www {
            return Some(create_google_config(&hostname_parent, params, true));
        }
        if params.include_subdomains {
            return Some(create_google_config(&hostname_parent, params, false));
        }
    }
    None
}

/// `GetAllGoogleConfigsForTesting`: every config in the table, and the www
/// config of each entry that has `duplicate_for_www`.
pub fn get_all_google_configs_for_testing() -> Vec<Config> {
    let mut configs = Vec::new();
    for (hostname, params) in GOOGLE_CONFIG_TABLE {
        configs.push(create_google_config(hostname, params, false));
        if params.duplicate_for_www {
            configs.push(create_google_config(hostname, params, true));
        }
    }
    configs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HasSameOriginCollector`. Checks domains, not origins.
    fn has_same_origin_collector(config: &Config) -> bool {
        config
            .collectors
            .iter()
            .any(|collector| collector.host() == config.origin.host())
    }

    #[test]
    fn configs_are_valid() {
        let configs = get_all_google_configs_for_testing();
        assert!(!configs.is_empty());
        for config in &configs {
            assert!(config.is_valid());
        }
    }

    #[test]
    fn table_is_sorted_and_unique() {
        for pair in GOOGLE_CONFIG_TABLE.windows(2) {
            assert!(pair[0].0 < pair[1].0);
        }
        assert_eq!(GOOGLE_CONFIG_TABLE.len(), 466);
    }

    #[test]
    fn maybe_get_google_config_cases() {
        // Includes subdomains and includes same-origin collector.
        let mut host = "google.ac";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
        assert!(config.include_subdomains);
        assert!(has_same_origin_collector(&config));

        // Includes subdomains and excludes same-origin collector.
        host = "2mdn.net";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
        assert!(config.include_subdomains);
        assert!(!has_same_origin_collector(&config));

        // Excludes subdomains and includes same-origin collector.
        host = "accounts.google.com";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
        assert!(!config.include_subdomains);
        assert!(has_same_origin_collector(&config));

        // Excludes subdomains and excludes same-origin collector.
        host = "ad.doubleclick.net";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
        assert!(!config.include_subdomains);
        assert!(!has_same_origin_collector(&config));

        // Sorted table boundary hits and misses.
        assert!(maybe_get_google_config("ytimg.com").is_some());
        assert!(maybe_get_google_config("").is_none());
        assert!(maybe_get_google_config("0.example").is_none());
        assert!(maybe_get_google_config("zzz.example").is_none());
    }

    #[test]
    fn maybe_get_google_config_subdomains() {
        // google.ac is duplicated for the www. subdomain.
        let mut host = "www.google.ac";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
        // Subdomains are not included for the www version.
        assert!(!config.include_subdomains);

        // Other subdomains match the parent config.
        host = "subdomain.google.ac";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), get_superdomain(host).as_bytes());
        assert!(config.include_subdomains);

        // 2mdn.net is not duplicated for www, but includes subdomains.
        host = "www.2mdn.net";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), get_superdomain(host).as_bytes());
        assert!(config.include_subdomains);

        // drive.google.com does not include subdomains and is not duplicated for www.
        assert!(maybe_get_google_config("subdomain.drive.google.com").is_none());
        assert!(maybe_get_google_config("www.drive.google.com").is_none());

        // accounts.google.com gets its own config: an exact match takes priority.
        host = "accounts.google.com";
        let config = maybe_get_google_config(host).expect("config");
        assert_eq!(config.origin.host(), host.as_bytes());
    }

    #[test]
    fn all_configs_include_www_duplicates() {
        // 466 entries, plus one www config for each entry with duplicate_for_www.
        let duplicates = GOOGLE_CONFIG_TABLE
            .iter()
            .filter(|entry| entry.1.duplicate_for_www)
            .count();
        assert_eq!(get_all_google_configs_for_testing().len(), 466 + duplicates);
    }
}
