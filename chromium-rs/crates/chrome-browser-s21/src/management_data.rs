// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/model/management_data.{h,cc}`.
//!
//! `ManagementData` keeps the management sources of a web app, with the install
//! URLs and other settings of each source. `entries` holds one
//! [`SourceData`] per active source, and `active_sources` is the set of the same
//! keys, kept in step by every method.
//!
//! The C++ `std::variant` of the per-source structs is the [`SourceData`] enum,
//! with one variant per source. The proto form is
//! [`crate::web_app_management_data_proto::ManagementData`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrome_browser_s10::web_app_management_type::{
    sources_with_install_urls, sources_with_placeholder, WebAppManagementType,
    WebAppManagementTypes,
};
use chromium_base::value::{Dict, List, Value};
use url_s2::gurl::GURL;

use crate::web_app_management_data_proto as proto;

/// `ManagementData::ParseError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// An install URL is not valid.
    InvalidInstallUrl,
    /// An additional policy id is empty.
    EmptyPolicyId,
}

/// The data of a source that has install URLs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UrlSource {
    install_urls: BTreeSet<GURL>,
}

/// The data of a source that has install URLs and `is_placeholder`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PlaceholderSource {
    install_urls: BTreeSet<GURL>,
    is_placeholder: bool,
}

/// `WebAppStoreSourceData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WebAppStoreSource {
    install_urls: BTreeSet<GURL>,
    // Extra terms to match this app against identifiers in admin policies
    // (shelf pinning, default file handlers, and so on).
    additional_policy_ids: BTreeSet<String>,
}

/// `ManagementData::ManagementSourceData`: one variant per source.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SourceData {
    System(UrlSource),
    Policy(PlaceholderSource),
    WebAppStore(WebAppStoreSource),
    Sync,
    Default(UrlSource),
    SubApp(UrlSource),
    Kiosk(PlaceholderSource),
    Oem(UrlSource),
    OneDriveIntegration(UrlSource),
    ApsDefault(UrlSource),
    IwaShimlessRma,
    IwaPolicy,
    IwaUserInstalled,
    UserInstalled,
}

impl SourceData {
    /// The `install_urls` member, for the sources that have one.
    fn install_urls(&self) -> Option<&BTreeSet<GURL>> {
        match self {
            Self::System(d)
            | Self::Default(d)
            | Self::SubApp(d)
            | Self::Oem(d)
            | Self::OneDriveIntegration(d)
            | Self::ApsDefault(d) => Some(&d.install_urls),
            Self::Policy(d) | Self::Kiosk(d) => Some(&d.install_urls),
            Self::WebAppStore(d) => Some(&d.install_urls),
            Self::Sync
            | Self::IwaShimlessRma
            | Self::IwaPolicy
            | Self::IwaUserInstalled
            | Self::UserInstalled => None,
        }
    }

    /// The `install_urls` member, mutably, for the sources that have one.
    fn install_urls_mut(&mut self) -> Option<&mut BTreeSet<GURL>> {
        match self {
            Self::System(d)
            | Self::Default(d)
            | Self::SubApp(d)
            | Self::Oem(d)
            | Self::OneDriveIntegration(d)
            | Self::ApsDefault(d) => Some(&mut d.install_urls),
            Self::Policy(d) | Self::Kiosk(d) => Some(&mut d.install_urls),
            Self::WebAppStore(d) => Some(&mut d.install_urls),
            Self::Sync
            | Self::IwaShimlessRma
            | Self::IwaPolicy
            | Self::IwaUserInstalled
            | Self::UserInstalled => None,
        }
    }

    /// The `is_placeholder` member, for the sources that have one.
    fn is_placeholder(&self) -> Option<bool> {
        match self {
            Self::Policy(d) | Self::Kiosk(d) => Some(d.is_placeholder),
            _ => None,
        }
    }

    /// The `additional_policy_ids` member, for `kWebAppStore`.
    fn additional_policy_ids(&self) -> Option<&BTreeSet<String>> {
        match self {
            Self::WebAppStore(d) => Some(&d.additional_policy_ids),
            _ => None,
        }
    }
}

/// `MakeDefaultSourceData`.
fn make_default_source_data(type_: WebAppManagementType) -> SourceData {
    match type_ {
        WebAppManagementType::System => SourceData::System(UrlSource::default()),
        WebAppManagementType::IwaShimlessRma => SourceData::IwaShimlessRma,
        WebAppManagementType::Kiosk => SourceData::Kiosk(PlaceholderSource::default()),
        WebAppManagementType::Policy => SourceData::Policy(PlaceholderSource::default()),
        WebAppManagementType::IwaPolicy => SourceData::IwaPolicy,
        WebAppManagementType::Oem => SourceData::Oem(UrlSource::default()),
        WebAppManagementType::SubApp => SourceData::SubApp(UrlSource::default()),
        WebAppManagementType::WebAppStore => SourceData::WebAppStore(WebAppStoreSource::default()),
        WebAppManagementType::OneDriveIntegration => {
            SourceData::OneDriveIntegration(UrlSource::default())
        }
        WebAppManagementType::Sync => SourceData::Sync,
        WebAppManagementType::UserInstalled => SourceData::UserInstalled,
        WebAppManagementType::IwaUserInstalled => SourceData::IwaUserInstalled,
        WebAppManagementType::ApsDefault => SourceData::ApsDefault(UrlSource::default()),
        WebAppManagementType::Default => SourceData::Default(UrlSource::default()),
    }
}

/// `ParseInstallUrls`.
fn parse_install_urls(proto_urls: &[String]) -> Result<BTreeSet<GURL>, ParseError> {
    let mut install_urls = BTreeSet::new();
    for url_str in proto_urls {
        let install_url = url_parse_s1::gurl(url_str);
        if !install_url.is_valid() {
            return Err(ParseError::InvalidInstallUrl);
        }
        install_urls.insert(install_url);
    }
    Ok(install_urls)
}

/// `WriteInstallUrls`.
///
/// # Panics
///
/// Panics if a URL is not valid. `add_install_url` never stores such a URL.
fn write_install_urls(install_urls: &BTreeSet<GURL>, out: &mut Vec<String>) {
    for url in install_urls {
        assert!(url.is_valid());
        // The spec of a valid URL is canonical ASCII.
        out.push(String::from_utf8_lossy(url.spec()).into_owned());
    }
}

static EMPTY_URLS: BTreeSet<GURL> = BTreeSet::new();
static EMPTY_POLICY_IDS: BTreeSet<String> = BTreeSet::new();

/// `web_app::ManagementData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManagementData {
    // Keyed by active sources. A source is active if and only if it is a key
    // here, even when its data has no fields.
    entries: BTreeMap<WebAppManagementType, SourceData>,
    // Cached set of the active sources. It matches the keys of `entries`.
    active_sources: WebAppManagementTypes,
}

impl ManagementData {
    /// `ManagementData::HasSource`.
    pub fn has_source(&self, type_: WebAppManagementType) -> bool {
        self.active_sources.contains(&type_)
    }

    /// `ManagementData::HasAnySources`.
    pub fn has_any_sources(&self) -> bool {
        !self.active_sources.is_empty()
    }

    /// `ManagementData::GetSources`.
    pub fn get_sources(&self) -> WebAppManagementTypes {
        self.active_sources.clone()
    }

    /// `ManagementData::AddSource`. Idempotent: an existing entry keeps its data.
    pub fn add_source(&mut self, type_: WebAppManagementType) {
        self.active_sources.insert(type_);
        self.entries
            .entry(type_)
            .or_insert_with(|| make_default_source_data(type_));
    }

    /// `ManagementData::RemoveSource`.
    pub fn remove_source(&mut self, type_: WebAppManagementType) {
        self.active_sources.remove(&type_);
        self.entries.remove(&type_);
    }

    /// `ManagementData::IsPlaceholder`.
    pub fn is_placeholder(&self, type_: WebAppManagementType) -> bool {
        self.entries
            .get(&type_)
            .and_then(SourceData::is_placeholder)
            .unwrap_or(false)
    }

    /// `ManagementData::SetIsPlaceholder`.
    ///
    /// # Panics
    ///
    /// Panics if `type_` has no placeholder field, or is not an active source.
    pub fn set_is_placeholder(&mut self, type_: WebAppManagementType, is_placeholder: bool) {
        assert!(
            sources_with_placeholder().contains(&type_),
            "{type_} has no placeholder"
        );
        match self.get_entry(type_) {
            SourceData::Policy(d) | SourceData::Kiosk(d) => d.is_placeholder = is_placeholder,
            _ => unreachable!("a placeholder source has a placeholder field"),
        }
    }

    /// `ManagementData::GetInstallUrls`.
    pub fn get_install_urls(&self, type_: WebAppManagementType) -> &BTreeSet<GURL> {
        match self.entries.get(&type_).and_then(SourceData::install_urls) {
            Some(urls) => urls,
            None => &EMPTY_URLS,
        }
    }

    /// `ManagementData::HasInstallUrl`: whether any source has `install_url`.
    pub fn has_install_url(&self, install_url: &GURL) -> bool {
        self.entries.values().any(|data| {
            data.install_urls()
                .is_some_and(|urls| urls.contains(install_url))
        })
    }

    /// `ManagementData::AddInstallUrl`.
    ///
    /// # Panics
    ///
    /// Panics if `install_url` is not valid, if `type_` does not take install
    /// URLs, or if `type_` is not an active source.
    pub fn add_install_url(&mut self, type_: WebAppManagementType, install_url: GURL) {
        assert!(install_url.is_valid());
        assert!(
            sources_with_install_urls().contains(&type_),
            "{type_} takes no install URLs"
        );
        match self.get_entry(type_).install_urls_mut() {
            Some(urls) => {
                urls.insert(install_url);
            }
            None => unreachable!("a source with install URLs has them"),
        }
    }

    /// `ManagementData::RemoveInstallUrl`. The source stays active even when its
    /// last URL is removed.
    pub fn remove_install_url(&mut self, type_: WebAppManagementType, install_url: &GURL) -> bool {
        match self
            .entries
            .get_mut(&type_)
            .and_then(SourceData::install_urls_mut)
        {
            Some(urls) => urls.remove(install_url),
            None => false,
        }
    }

    /// `ManagementData::AddAdditionalPolicyId`.
    ///
    /// # Panics
    ///
    /// Panics if `policy_id` is empty, or if `kWebAppStore` is not an active
    /// source.
    pub fn add_additional_policy_id(&mut self, policy_id: String) {
        assert!(!policy_id.is_empty());
        match self.get_entry(WebAppManagementType::WebAppStore) {
            SourceData::WebAppStore(d) => {
                d.additional_policy_ids.insert(policy_id);
            }
            _ => unreachable!("kWebAppStore holds WebAppStoreSourceData"),
        }
    }

    /// `ManagementData::GetAdditionalPolicyIds`: the ids of `kWebAppStore`, or an
    /// empty set if it is not active.
    pub fn get_additional_policy_ids(&self) -> &BTreeSet<String> {
        match self
            .entries
            .get(&WebAppManagementType::WebAppStore)
            .and_then(SourceData::additional_policy_ids)
        {
            Some(ids) => ids,
            None => &EMPTY_POLICY_IDS,
        }
    }

    /// `ManagementData::Parse`. An empty `proto` succeeds with no active sources.
    pub fn parse(proto: &proto::ManagementData) -> Result<ManagementData, ParseError> {
        let mut result = ManagementData::default();
        if let Some(p) = &proto.system {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(WebAppManagementType::System, SourceData::System(data));
        }
        if let Some(p) = &proto.policy {
            let data = parse_placeholder_source(p)?;
            result.insert_entry(WebAppManagementType::Policy, SourceData::Policy(data));
        }
        if let Some(p) = &proto.web_app_store {
            let install_urls = parse_install_urls(&p.install_urls)?;
            let mut additional_policy_ids = BTreeSet::new();
            for policy_id in &p.additional_policy_ids {
                if policy_id.is_empty() {
                    return Err(ParseError::EmptyPolicyId);
                }
                additional_policy_ids.insert(policy_id.clone());
            }
            result.insert_entry(
                WebAppManagementType::WebAppStore,
                SourceData::WebAppStore(WebAppStoreSource {
                    install_urls,
                    additional_policy_ids,
                }),
            );
        }
        if proto.sync.is_some() {
            result.insert_entry(WebAppManagementType::Sync, SourceData::Sync);
        }
        if let Some(p) = &proto.default_source {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(WebAppManagementType::Default, SourceData::Default(data));
        }
        if let Some(p) = &proto.sub_app {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(WebAppManagementType::SubApp, SourceData::SubApp(data));
        }
        if let Some(p) = &proto.kiosk {
            let data = parse_placeholder_source(p)?;
            result.insert_entry(WebAppManagementType::Kiosk, SourceData::Kiosk(data));
        }
        if let Some(p) = &proto.oem {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(WebAppManagementType::Oem, SourceData::Oem(data));
        }
        if let Some(p) = &proto.one_drive_integration {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(
                WebAppManagementType::OneDriveIntegration,
                SourceData::OneDriveIntegration(data),
            );
        }
        if let Some(p) = &proto.aps_default {
            let data = parse_url_source(&p.install_urls)?;
            result.insert_entry(
                WebAppManagementType::ApsDefault,
                SourceData::ApsDefault(data),
            );
        }
        if proto.iwa_shimless_rma.is_some() {
            result.insert_entry(
                WebAppManagementType::IwaShimlessRma,
                SourceData::IwaShimlessRma,
            );
        }
        if proto.iwa_policy.is_some() {
            result.insert_entry(WebAppManagementType::IwaPolicy, SourceData::IwaPolicy);
        }
        if proto.iwa_user_installed.is_some() {
            result.insert_entry(
                WebAppManagementType::IwaUserInstalled,
                SourceData::IwaUserInstalled,
            );
        }
        if proto.user_installed.is_some() {
            result.insert_entry(
                WebAppManagementType::UserInstalled,
                SourceData::UserInstalled,
            );
        }
        Ok(result)
    }

    /// `ManagementData::ToProto`.
    pub fn to_proto(&self) -> proto::ManagementData {
        let mut out = proto::ManagementData::default();
        for data in self.entries.values() {
            match data {
                SourceData::System(d) => write_install_urls(
                    &d.install_urls,
                    &mut out.system.get_or_insert_default().install_urls,
                ),
                SourceData::Policy(d) => {
                    let p = out.policy.get_or_insert_default();
                    write_install_urls(&d.install_urls, &mut p.install_urls);
                    p.is_placeholder = Some(d.is_placeholder);
                }
                SourceData::WebAppStore(d) => {
                    let p = out.web_app_store.get_or_insert_default();
                    write_install_urls(&d.install_urls, &mut p.install_urls);
                    for policy_id in &d.additional_policy_ids {
                        assert!(!policy_id.is_empty());
                        p.additional_policy_ids.push(policy_id.clone());
                    }
                }
                SourceData::Sync => {
                    out.sync.get_or_insert_default();
                }
                SourceData::Default(d) => write_install_urls(
                    &d.install_urls,
                    &mut out.default_source.get_or_insert_default().install_urls,
                ),
                SourceData::SubApp(d) => write_install_urls(
                    &d.install_urls,
                    &mut out.sub_app.get_or_insert_default().install_urls,
                ),
                SourceData::Kiosk(d) => {
                    let p = out.kiosk.get_or_insert_default();
                    write_install_urls(&d.install_urls, &mut p.install_urls);
                    p.is_placeholder = Some(d.is_placeholder);
                }
                SourceData::Oem(d) => write_install_urls(
                    &d.install_urls,
                    &mut out.oem.get_or_insert_default().install_urls,
                ),
                SourceData::OneDriveIntegration(d) => write_install_urls(
                    &d.install_urls,
                    &mut out
                        .one_drive_integration
                        .get_or_insert_default()
                        .install_urls,
                ),
                SourceData::ApsDefault(d) => write_install_urls(
                    &d.install_urls,
                    &mut out.aps_default.get_or_insert_default().install_urls,
                ),
                SourceData::IwaShimlessRma => {
                    out.iwa_shimless_rma.get_or_insert_default();
                }
                SourceData::IwaPolicy => {
                    out.iwa_policy.get_or_insert_default();
                }
                SourceData::IwaUserInstalled => {
                    out.iwa_user_installed.get_or_insert_default();
                }
                SourceData::UserInstalled => {
                    out.user_installed.get_or_insert_default();
                }
            }
        }
        out
    }

    /// `ManagementData::AsDebugValue`: a dictionary keyed by the source names.
    pub fn as_debug_value(&self) -> Dict {
        let mut root = Dict::new();
        for (type_, data) in &self.entries {
            let mut dict = Dict::new();
            if let Some(urls) = data.install_urls() {
                let list: List = urls
                    .iter()
                    .map(|url| Value::String(String::from_utf8_lossy(url.spec()).into_owned()))
                    .collect();
                dict.insert("install_urls".to_string(), Value::List(list));
            }
            if let Some(is_placeholder) = data.is_placeholder() {
                dict.insert("is_placeholder".to_string(), Value::Bool(is_placeholder));
            }
            if let Some(policy_ids) = data.additional_policy_ids() {
                let list: List = policy_ids.iter().cloned().map(Value::String).collect();
                dict.insert("additional_policy_ids".to_string(), Value::List(list));
            }
            root.insert(type_.to_string(), Value::Dict(dict));
        }
        root
    }

    /// `ManagementData::GetEntry`.
    ///
    /// # Panics
    ///
    /// Panics if `type_` is not an active source.
    fn get_entry(&mut self, type_: WebAppManagementType) -> &mut SourceData {
        assert!(self.has_source(type_), "{type_} is not an active source");
        match self.entries.get_mut(&type_) {
            Some(data) => data,
            None => unreachable!("active sources are the keys of entries"),
        }
    }

    fn insert_entry(&mut self, type_: WebAppManagementType, data: SourceData) {
        self.active_sources.insert(type_);
        self.entries.entry(type_).or_insert(data);
    }
}

/// Parses a source with install URLs only.
fn parse_url_source(install_urls: &[String]) -> Result<UrlSource, ParseError> {
    Ok(UrlSource {
        install_urls: parse_install_urls(install_urls)?,
    })
}

/// Parses a source with install URLs and `is_placeholder`.
fn parse_placeholder_source(
    p: &proto::PlaceholderSourceData,
) -> Result<PlaceholderSource, ParseError> {
    Ok(PlaceholderSource {
        install_urls: parse_install_urls(&p.install_urls)?,
        is_placeholder: p.is_placeholder.unwrap_or(false),
    })
}

/// `base::Value::DebugString()`: the JSON that `JSONWriter` writes with
/// `OPTIONS_PRETTY_PRINT`. A line break follows each `{`, and each member is on
/// its own line, indented by three spaces per level. A list is written on one
/// line with a space inside the brackets. Scalars are written by
/// `Value::to_json`.
pub(crate) fn debug_string(value: &Value) -> String {
    let mut out = String::new();
    write_pretty(value, 0, &mut out);
    out
}

fn write_pretty(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Dict(dict) => {
            out.push_str("{\n");
            for (index, (key, member)) in dict.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.extend(std::iter::repeat_n(' ', (depth + 1) * 3));
                out.push_str(&Value::String(key.clone()).to_json());
                out.push_str(": ");
                write_pretty(member, depth + 1, out);
            }
            if !dict.is_empty() {
                out.push('\n');
            }
            out.extend(std::iter::repeat_n(' ', depth * 3));
            out.push('}');
        }
        Value::List(list) => {
            out.push_str("[ ");
            for (index, member) in list.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_pretty(member, depth, out);
            }
            out.push_str(" ]");
        }
        scalar => out.push_str(&scalar.to_json()),
    }
}

impl fmt::Display for ManagementData {
    /// `operator<<(std::ostream&, const ManagementData&)`: the
    /// `DebugString()` of `as_debug_value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&debug_string(&Value::Dict(self.as_debug_value())))
    }
}
