// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tag parser. Port of the anonymous-namespace parsing code and `Parse`
//! in `tag.cc`.

use chromium_base::strings::{string_to_int, trim_ascii_whitespace};

use crate::query_string::{self, Attribute};
use crate::tag::{AppArgs, BrowserType, ErrorCode, NeedsAdmin, TagArgs, BROWSER_TYPE_MAX};
use crate::tag_internal::*;

/// The character that may not appear anywhere in a tag.
const DISALLOWED_CHAR_IN_TAG: char = '/';

/// A parse function for one global attribute.
type GlobalParseFn = fn(&str, &mut TagArgs) -> ErrorCode;
/// A parse function for one app attribute.
type AppParseFn = fn(&str, &mut AppArgs) -> ErrorCode;
/// A parse function for one runtime mode attribute.
type RuntimeModeParseFn = fn(&str, &mut crate::tag::RuntimeModeArgs) -> ErrorCode;
/// A parse function for one installer data attribute. `current_app_index` is
/// the app the data applies to, once one has been chosen.
type InstallerDataParseFn = fn(&str, &mut TagArgs, &mut Option<usize>) -> ErrorCode;

/// Looks up `name` in a table. Names are ASCII and compare without case.
fn find_attribute<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, parse)| *parse)
}

fn parse_needs_admin_enum(value: &str) -> Option<NeedsAdmin> {
    if value.eq_ignore_ascii_case("false") {
        Some(NeedsAdmin::No)
    } else if value.eq_ignore_ascii_case("true") {
        Some(NeedsAdmin::Yes)
    } else if value.eq_ignore_ascii_case("prefers") {
        Some(NeedsAdmin::Prefers)
    } else {
        None
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else {
        None
    }
}

mod global_attributes {
    use super::*;

    pub fn parse_bundle_name(value: &str, args: &mut TagArgs) -> ErrorCode {
        let value = trim_ascii_whitespace(value);
        if value.is_empty() {
            return ErrorCode::GlobalBundleNameCannotBeWhitespace;
        }
        args.bundle_name = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_installation_id(value: &str, args: &mut TagArgs) -> ErrorCode {
        args.installation_id = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_brand_code(value: &str, args: &mut TagArgs) -> ErrorCode {
        args.brand_code = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_client_id(value: &str, args: &mut TagArgs) -> ErrorCode {
        args.client_id = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_omaha_experiment_labels(value: &str, args: &mut TagArgs) -> ErrorCode {
        let value = trim_ascii_whitespace(value);
        if value.is_empty() {
            return ErrorCode::GlobalExperimentLabelsCannotBeWhitespace;
        }
        args.experiment_labels = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_referral_id(value: &str, args: &mut TagArgs) -> ErrorCode {
        args.referral_id = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_browser_type(value: &str, args: &mut TagArgs) -> ErrorCode {
        let Some(browser_type) = string_to_int::<i32>(value) else {
            return ErrorCode::GlobalBrowserTypeIsInvalid;
        };
        if browser_type < 0 {
            return ErrorCode::GlobalBrowserTypeIsInvalid;
        }
        // Values from kMax up are accepted, and mean "unknown".
        args.browser_type = Some(if browser_type < BROWSER_TYPE_MAX {
            BrowserType::from_value(browser_type).unwrap_or(BrowserType::Unknown)
        } else {
            BrowserType::Unknown
        });
        ErrorCode::Success
    }

    pub fn parse_language(value: &str, args: &mut TagArgs) -> ErrorCode {
        // The language is passed on even when it is not supported, so the
        // installer can pick its own language.
        args.language = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_flighting(value: &str, args: &mut TagArgs) -> ErrorCode {
        let Some(flighting) = parse_bool(value) else {
            return ErrorCode::GlobalFlightingValueIsNotABoolean;
        };
        args.flighting = Some(flighting);
        ErrorCode::Success
    }

    pub fn parse_usage_stats(value: &str, args: &mut TagArgs) -> ErrorCode {
        let Some(tristate) = string_to_int::<i32>(value) else {
            return ErrorCode::GlobalUsageStatsValueIsInvalid;
        };
        match tristate {
            0 => args.usage_stats_enable = Some(false),
            1 => args.usage_stats_enable = Some(true),
            // 2 means "no preference", the same as leaving it out.
            2 => args.usage_stats_enable = None,
            _ => return ErrorCode::GlobalUsageStatsValueIsInvalid,
        }
        ErrorCode::Success
    }

    /// Adds an app to the list in `args`. The id must be ASCII.
    pub fn parse_app_id(value: &str, args: &mut TagArgs) -> ErrorCode {
        if !value.is_ascii() {
            return ErrorCode::AppAppIdIsNotValid;
        }
        let Some(app) = AppArgs::new(value) else {
            return ErrorCode::AppAppIdIsNotValid;
        };
        args.apps.push(app);
        ErrorCode::Success
    }

    pub fn parse_runtime_mode(value: &str, args: &mut TagArgs) -> ErrorCode {
        for expected in ["true", "persist", "false"] {
            if expected.eq_ignore_ascii_case(value) {
                args.runtime_mode = Some(crate::tag::RuntimeModeArgs::default());
                return ErrorCode::Success;
            }
        }
        ErrorCode::GlobalRuntimeModeValueIsInvalid
    }

    pub const TABLE: &[(&str, GlobalParseFn)] = &[
        (TAG_ARG_BUNDLE_NAME, parse_bundle_name),
        (TAG_ARG_INSTALLATION_ID, parse_installation_id),
        (TAG_ARG_BRAND_CODE, parse_brand_code),
        (TAG_ARG_CLIENT_ID, parse_client_id),
        (
            TAG_ARG_OMAHA_EXPERIMENT_LABELS,
            parse_omaha_experiment_labels,
        ),
        (TAG_ARG_REFERRAL_ID, parse_referral_id),
        (TAG_ARG_BROWSER_TYPE, parse_browser_type),
        (TAG_ARG_LANGUAGE, parse_language),
        (TAG_ARG_FLIGHTING, parse_flighting),
        (TAG_ARG_USAGE_STATS, parse_usage_stats),
        (TAG_ARG_APP_ID, parse_app_id),
        (TAG_ARG_RUNTIME_MODE, parse_runtime_mode),
    ];
}

mod app_attributes {
    use super::*;

    pub fn parse_additional_parameters(value: &str, args: &mut AppArgs) -> ErrorCode {
        args.ap = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_experiment_labels(value: &str, args: &mut AppArgs) -> ErrorCode {
        let value = trim_ascii_whitespace(value);
        if value.is_empty() {
            return ErrorCode::AppExperimentLabelsCannotBeWhitespace;
        }
        args.experiment_labels = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_app_name(value: &str, args: &mut AppArgs) -> ErrorCode {
        let value = trim_ascii_whitespace(value);
        if value.is_empty() {
            return ErrorCode::AppAppNameCannotBeWhitespace;
        }
        args.app_name = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_needs_admin(value: &str, args: &mut AppArgs) -> ErrorCode {
        let Some(needs_admin) = parse_needs_admin_enum(value) else {
            return ErrorCode::AppNeedsAdminValueIsInvalid;
        };
        args.needs_admin = Some(needs_admin);
        ErrorCode::Success
    }

    pub fn parse_install_data_index(value: &str, args: &mut AppArgs) -> ErrorCode {
        args.install_data_index = value.to_string();
        ErrorCode::Success
    }

    pub fn parse_untrusted_data(value: &str, args: &mut AppArgs) -> ErrorCode {
        args.untrusted_data = value.to_string();
        ErrorCode::Success
    }

    pub const TABLE: &[(&str, AppParseFn)] = &[
        (APP_ARG_ADDITIONAL_PARAMETERS, parse_additional_parameters),
        (APP_ARG_EXPERIMENT_LABELS, parse_experiment_labels),
        (APP_ARG_APP_NAME, parse_app_name),
        (TAG_ARG_NEEDS_ADMIN, parse_needs_admin),
        (APP_ARG_INSTALL_DATA_INDEX, parse_install_data_index),
        (APP_ARG_UNTRUSTED_DATA, parse_untrusted_data),
    ];
}

mod runtime_mode_attributes {
    use super::*;
    use crate::tag::RuntimeModeArgs;

    pub fn parse_needs_admin(value: &str, args: &mut RuntimeModeArgs) -> ErrorCode {
        let Some(needs_admin) = parse_needs_admin_enum(value) else {
            return ErrorCode::RuntimeModeNeedsAdminValueIsInvalid;
        };
        args.needs_admin = Some(needs_admin);
        ErrorCode::Success
    }

    pub const TABLE: &[(&str, RuntimeModeParseFn)] = &[(TAG_ARG_NEEDS_ADMIN, parse_needs_admin)];
}

mod installer_data_attributes {
    use super::*;

    /// Finds the app with `value` as its id and stores its index. The last
    /// match wins. If no app matches, the index is only set when an earlier
    /// call already set it.
    pub fn find_app_id_in_tag_args(
        value: &str,
        args: &mut TagArgs,
        current_app_index: &mut Option<usize>,
    ) -> ErrorCode {
        if !value.is_ascii() {
            return ErrorCode::AppAppIdIsNotValid;
        }

        for (i, app) in args.apps.iter().enumerate() {
            if app.app_id.eq_ignore_ascii_case(value) {
                *current_app_index = Some(i);
            }
        }

        if current_app_index.is_none() {
            return ErrorCode::AppInstallerDataAppIdNotFound;
        }
        ErrorCode::Success
    }

    pub fn parse_installer_data(
        value: &str,
        args: &mut TagArgs,
        current_app_index: &mut Option<usize>,
    ) -> ErrorCode {
        let Some(index) = *current_app_index else {
            return ErrorCode::AppInstallerDataInstallerDataCannotBeSpecifiedBeforeAppId;
        };
        match args.apps.get_mut(index) {
            Some(app) => {
                app.encoded_installer_data = value.to_string();
                ErrorCode::Success
            }
            // The index is always one we found in `apps`. Report it as not
            // found rather than panic if that ever changes.
            None => ErrorCode::AppInstallerDataAppIdNotFound,
        }
    }

    pub const TABLE: &[(&str, InstallerDataParseFn)] = &[
        (TAG_ARG_APP_ID, find_app_id_in_tag_args),
        (APP_ARG_INSTALLER_DATA, parse_installer_data),
    ];
}

/// Parses the global and app attributes in `tag`.
fn parse_tag(tag: &str, args: &mut TagArgs) -> ErrorCode {
    let attributes: Vec<Attribute> = query_string::split(tag, true);
    for (name, value) in &attributes {
        if let Some(parse) = find_attribute(global_attributes::TABLE, name) {
            if value.is_empty() {
                return ErrorCode::AttributeMustHaveValue;
            }
            let result = parse(value, args);
            if result != ErrorCode::Success {
                return result;
            }
        } else if let Some(parse) = args
            .runtime_mode
            .is_some()
            .then(|| find_attribute(runtime_mode_attributes::TABLE, name))
            .flatten()
        {
            if value.is_empty() {
                return ErrorCode::AttributeMustHaveValue;
            }
            let Some(runtime_mode) = args.runtime_mode.as_mut() else {
                return ErrorCode::UnrecognizedName;
            };
            let result = parse(value, runtime_mode);
            if result != ErrorCode::Success {
                return result;
            }
        } else if let Some(parse) = find_attribute(app_attributes::TABLE, name) {
            if args.apps.is_empty() {
                return ErrorCode::AppAppIdNotSpecified;
            }
            if value.is_empty() {
                return ErrorCode::AttributeMustHaveValue;
            }
            let Some(current_app) = args.apps.last_mut() else {
                return ErrorCode::AppAppIdNotSpecified;
            };
            let result = parse(value, current_app);
            if result != ErrorCode::Success {
                return result;
            }
        } else {
            return ErrorCode::UnrecognizedName;
        }
    }

    // The bundle name falls back to the first app's name.
    if args.bundle_name.is_empty() {
        if let Some(first) = args.apps.first() {
            args.bundle_name = first.app_name.clone();
        }
    }
    args.tag_string = tag.to_string();
    args.attributes = attributes;

    ErrorCode::Success
}

/// Parses the per-app installer data. The values are not unescaped, because
/// installer data is already URL-encoded.
fn parse_app_installer_data_args(app_installer_data_args: &str, args: &mut TagArgs) -> ErrorCode {
    let mut current_app_index: Option<usize> = None;
    for (name, value) in query_string::split(app_installer_data_args, false) {
        if value.is_empty() {
            return ErrorCode::AttributeMustHaveValue;
        }
        let Some(parse) = find_attribute(installer_data_attributes::TABLE, &name) else {
            return ErrorCode::UnrecognizedName;
        };
        let result = parse(&value, args, &mut current_app_index);
        if result != ErrorCode::Success {
            return result;
        }
    }
    ErrorCode::Success
}

/// Returns true if `args` has no disallowed character.
fn is_valid_args(args: &str) -> bool {
    !args.contains(DISALLOWED_CHAR_IN_TAG)
}

/// Parses `tag` and the optional `app_installer_data_args` into `args`. See
/// `tag.h` for the keys and their rules.
pub fn parse(tag: &str, app_installer_data_args: Option<&str>, args: &mut TagArgs) -> ErrorCode {
    if !is_valid_args(tag) {
        return ErrorCode::TagIsInvalid;
    }

    let result = parse_tag(tag, args);
    if result != ErrorCode::Success {
        return result;
    }

    let Some(installer_args) = app_installer_data_args else {
        return ErrorCode::Success;
    };
    if !is_valid_args(installer_args) {
        return ErrorCode::TagIsInvalid;
    }
    parse_app_installer_data_args(installer_args, args)
}
