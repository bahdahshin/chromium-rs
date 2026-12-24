// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parser and internal helper tests in `tag_unittest.cc`. The
//! binary format tests are not here. See `lib.rs`.

use crate::parse::parse;
use crate::tag::internal::{advance_it, check_range};
use crate::tag::{
    binary_read_tag_string, binary_write_tag_contents, get_tag_from_tag_string, read_tag,
    read_tag_and_offset, AppArgs, BinaryFormat, BrowserType, ErrorCode, NeedsAdmin, ReadTagResult,
    RuntimeModeArgs, TagArgs, BROWSER_TYPE_MAX, MAX_TAG_STRING_BYTES, TAG_MAGIC_UTF8,
};

const APP_GUID_LOWER: &str = "8617ee50-f91c-4dc1-b937-0969eef59b0b";
const APP_GUID_2: &str = "D0324988-DA8A-49e5-BCE5-925FCD04EAB7";

fn app(app_id: &str) -> AppArgs {
    AppArgs::new(app_id).expect("test app ids are not empty")
}

/// Compares the fields that `ExpectTagArgsEqual` compares in the C++ tests.
/// `untrusted_data`, `flighting` and `attributes` are not compared there.
fn assert_tag_args_equal(actual: &TagArgs, expected: &TagArgs) {
    assert_eq!(actual.bundle_name, expected.bundle_name);
    assert_eq!(actual.installation_id, expected.installation_id);
    assert_eq!(actual.brand_code, expected.brand_code);
    assert_eq!(actual.client_id, expected.client_id);
    assert_eq!(actual.experiment_labels, expected.experiment_labels);
    assert_eq!(actual.referral_id, expected.referral_id);
    assert_eq!(actual.language, expected.language);
    assert_eq!(actual.browser_type, expected.browser_type);
    assert_eq!(actual.usage_stats_enable, expected.usage_stats_enable);

    assert_eq!(actual.apps.len(), expected.apps.len());
    for (actual_app, expected_app) in actual.apps.iter().zip(&expected.apps) {
        assert_eq!(actual_app.app_id, expected_app.app_id);
        assert_eq!(actual_app.app_name, expected_app.app_name);
        assert_eq!(actual_app.needs_admin, expected_app.needs_admin);
        assert_eq!(actual_app.ap, expected_app.ap);
        assert_eq!(
            actual_app.encoded_installer_data,
            expected_app.encoded_installer_data
        );
        assert_eq!(
            actual_app.install_data_index,
            expected_app.install_data_index
        );
        assert_eq!(actual_app.experiment_labels, expected_app.experiment_labels);
    }

    assert_eq!(actual.runtime_mode, expected.runtime_mode);
}

fn verify_tag_parse_success(tag: &str, installer_data: Option<&str>, expected: TagArgs) {
    let mut actual = TagArgs::default();
    assert_eq!(ErrorCode::Success, parse(tag, installer_data, &mut actual));
    assert_tag_args_equal(&actual, &expected);
}

fn verify_tag_parse_fail(tag: &str, installer_data: Option<&str>, expected: ErrorCode) {
    let mut args = TagArgs::default();
    assert_eq!(expected, parse(tag, installer_data, &mut args));
}

/// A binary whose tag is `tag`, and which writes back whatever it is given.
struct FakeBinary {
    tag: Option<Vec<u8>>,
}

impl BinaryFormat for FakeBinary {
    fn tag(&self) -> Option<Vec<u8>> {
        self.tag.clone()
    }
    fn set_tag(&self, tag: &[u8]) -> Option<Vec<u8>> {
        Some(tag.to_vec())
    }
}

#[test]
fn invalid_value_name_is_superset_of_valid_name() {
    verify_tag_parse_fail(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname1=Hello",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn app_name_space_for_value() {
    verify_tag_parse_fail(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname= ",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn app_name_encoded_space_for_value() {
    verify_tag_parse_fail(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname=%20",
        None,
        ErrorCode::AppAppNameCannotBeWhitespace,
    );
}

#[test]
fn app_name_valid() {
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname=Test",
        None,
        TagArgs {
            bundle_name: "Test".into(),
            apps: vec![AppArgs {
                app_name: "Test".into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

// This must work because the enterprise MSI code assumes spaces are allowed.
#[test]
fn app_name_with_space() {
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname=Test App",
        None,
        TagArgs {
            bundle_name: "Test App".into(),
            apps: vec![AppArgs {
                app_name: "Test App".into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_name_with_space_at_end() {
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname= T Ap p ",
        None,
        TagArgs {
            bundle_name: "T Ap p".into(),
            apps: vec![AppArgs {
                app_name: "T Ap p".into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_name_with_encoded_spaces_at_end() {
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname=%20T%20Ap%20p%20",
        None,
        TagArgs {
            bundle_name: "T Ap p".into(),
            apps: vec![AppArgs {
                app_name: "T Ap p".into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_name_with_multiple_spaces() {
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname= T Ap p",
        None,
        TagArgs {
            bundle_name: "T Ap p".into(),
            apps: vec![AppArgs {
                app_name: "T Ap p".into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_name_unicode() {
    let non_ascii_name = "रहा";
    verify_tag_parse_success(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname=%E0%A4%B0%E0%A4%B9%E0%A4%BE",
        None,
        TagArgs {
            bundle_name: non_ascii_name.into(),
            apps: vec![AppArgs {
                app_name: non_ascii_name.into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_name_unicode2() {
    let non_ascii_name = "स्थापित कर रहा है।";
    let escaped = "%E0%A4%B8%E0%A5%8D%E0%A4%A5%E0%A4%BE%E0%A4%AA%E0%A4%BF\
                   %E0%A4%A4%20%E0%A4%95%E0%A4%B0%20%E0%A4%B0%E0%A4%B9%E0\
                   %A4%BE%20%E0%A4%B9%E0%A5%88%E0%A5%A4";
    let tag = format!("appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname={escaped}");
    verify_tag_parse_success(
        &tag,
        None,
        TagArgs {
            bundle_name: non_ascii_name.into(),
            apps: vec![AppArgs {
                app_name: non_ascii_name.into(),
                ..app(APP_GUID_2)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            ..Default::default()
        },
    );
}

#[test]
fn app_id_not_ascii() {
    verify_tag_parse_fail("appguid=रहा", None, ErrorCode::AppAppIdIsNotValid);
}

// Most tests here do not reflect this, but appids can be non-GUID ASCII
// strings.
#[test]
fn app_id_not_a_guid() {
    verify_tag_parse_success(
        "appguid=non-guid-id",
        None,
        TagArgs {
            apps: vec![app("non-guid-id")],
            ..Default::default()
        },
    );
}

#[test]
fn app_id_case_insensitive() {
    verify_tag_parse_success(
        "appguid=ShouldBeCaseInsensitive",
        None,
        TagArgs {
            apps: vec![app("shouldbecaseinsensitive")],
            ..Default::default()
        },
    );
}

#[test]
fn no_runtime_mode_or_app_only_needs_admin_value() {
    verify_tag_parse_fail("needsadmin=true", None, ErrorCode::AppAppIdNotSpecified);
}

#[test]
fn needs_admin_invalid() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=Hello",
        None,
        ErrorCode::AppNeedsAdminValueIsInvalid,
    );
}

#[test]
fn needs_admin_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin= ",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn needs_admin_true_upper_case_t() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=True",
        None,
        TagArgs {
            apps: vec![AppArgs {
                needs_admin: Some(NeedsAdmin::Yes),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn needs_admin_true_lower_case_t() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=true",
        None,
        TagArgs {
            apps: vec![AppArgs {
                needs_admin: Some(NeedsAdmin::Yes),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn needs_false_upper_case_f() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=False",
        None,
        TagArgs {
            apps: vec![AppArgs {
                needs_admin: Some(NeedsAdmin::No),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn needs_admin_false_lower_case_f() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=false",
        None,
        TagArgs {
            apps: vec![AppArgs {
                needs_admin: Some(NeedsAdmin::No),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

//
// Test the handling of the contents of the extra arguments.
//

#[test]
fn assignment_only() {
    verify_tag_parse_fail("=", None, ErrorCode::UnrecognizedName);
}

#[test]
fn extra_assignment1() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1=",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn extra_assignment2() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&=usagestats=1",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn extra_assignment3() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1&=",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn extra_assignment4() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&=&usagestats=1",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn value_without_name() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&=hello",
        None,
        ErrorCode::UnrecognizedName,
    );
}

// Also tests ending extra arguments with '='.
#[test]
fn name_without_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn name_without_value_before_next_argument() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=&client=hello",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn name_without_argument_separator_after_int_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1client=hello",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn name_without_argument_separator_after_string_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=yesclient=hello",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn tag_has_double_ampersand() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1&&client=hello",
        Some("appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&installerdata=foobar"),
        TagArgs {
            apps: vec![AppArgs {
                encoded_installer_data: "foobar".into(),
                ..app(APP_GUID_LOWER)
            }],
            usage_stats_enable: Some(true),
            client_id: "hello".into(),
            ..Default::default()
        },
    );
}

#[test]
fn tag_ampersand_only() {
    verify_tag_parse_success("&", None, TagArgs::default());
}

#[test]
fn tag_begins_in_ampersand() {
    verify_tag_parse_success(
        "&appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn tag_ends_in_ampersand() {
    verify_tag_parse_success(
        "&appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1&",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn whitespace_only() {
    for whitespace in ["", " ", "\t", "\r", "\n", "\r\n"] {
        verify_tag_parse_success(whitespace, None, TagArgs::default());
    }
}

//
// Test the parsing of the extra command and its arguments into a string.
//

#[test]
fn one_valid_attribute() {
    verify_tag_parse_success(
        "&appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn two_valid_attributes() {
    verify_tag_parse_success(
        "&appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1&client=hello",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(true),
            client_id: "hello".into(),
            ..Default::default()
        },
    );
}

#[test]
fn tag_has_switch_in_the_middle() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1/other_value=9",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn tag_has_double_quote_in_the_middle() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1\"/other_value=9",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn tag_has_double_quote_in_the_middle_and_no_forward_slash() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1\"other_value=9",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn tag_has_space_and_forward_slash_before_quote() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1 /other_value=9",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn tag_has_forward_slash_before_quote() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1/other_value=9",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn attribute_specified_twice() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1\" \"client=10",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn white_space_before_args1() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B& usagestats=1",
        None,
        TagArgs {
            apps: vec![app("8617EE50-F91C-4DC1-B937-0969EEF59B0B")],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn white_space_before_args2() {
    verify_tag_parse_success(
        "\tappguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app("8617EE50-F91C-4DC1-B937-0969EEF59B0B")],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn white_space_before_args3() {
    verify_tag_parse_success(
        "\rappguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app("8617EE50-F91C-4DC1-B937-0969EEF59B0B")],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn white_space_before_args4() {
    verify_tag_parse_success(
        "\nappguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app("8617EE50-F91C-4DC1-B937-0969EEF59B0B")],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn white_space_before_args5() {
    verify_tag_parse_success(
        "\r\nusagestats=1",
        None,
        TagArgs {
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn forward_slash1() {
    verify_tag_parse_fail("/", None, ErrorCode::TagIsInvalid);
}

#[test]
fn forward_slash2() {
    verify_tag_parse_fail(
        "/ appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn backward_slash1() {
    verify_tag_parse_fail("\\", None, ErrorCode::UnrecognizedName);
}

#[test]
fn backward_slash2() {
    verify_tag_parse_fail(
        "\\appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn backward_slash3() {
    verify_tag_parse_fail(
        "\\ appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn app_args_must_have_value() {
    for tag in [
        "appguid",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&ap",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&experiments",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&appname",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&installdataindex",
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&untrusteddata",
    ] {
        verify_tag_parse_fail(tag, None, ErrorCode::AttributeMustHaveValue);
    }
}

//
// Test specific extra commands.
//

#[test]
fn usage_stats_outside_extra_command() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&/usagestats",
        None,
        ErrorCode::TagIsInvalid,
    );
}

#[test]
fn usage_stats_on() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=1",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(true),
            ..Default::default()
        },
    );
}

#[test]
fn usage_stats_off() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=0",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            usage_stats_enable: Some(false),
            ..Default::default()
        },
    );
}

#[test]
fn usage_stats_none() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=2",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            ..Default::default()
        },
    );
}

#[test]
fn usage_stats_invalid_positive_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=3",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn usage_stats_invalid_negative_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=-1",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn usage_stats_value_is_string() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&usagestats=true",
        None,
        ErrorCode::GlobalUsageStatsValueIsInvalid,
    );
}

#[test]
fn bundle_name_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&bundlename=Google%20Bundle",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            bundle_name: "Google Bundle".into(),
            ..Default::default()
        },
    );
}

#[test]
fn bundle_name_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&bundlename= ",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn bundle_name_encoded_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&bundlename=%20",
        None,
        ErrorCode::GlobalBundleNameCannotBeWhitespace,
    );
}

#[test]
fn bundle_name_not_present_but_app_name_is() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&appname=Google%20Chrome",
        None,
        TagArgs {
            apps: vec![AppArgs {
                app_name: "Google Chrome".into(),
                ..app(APP_GUID_LOWER)
            }],
            bundle_name: "Google Chrome".into(),
            ..Default::default()
        },
    );
}

#[test]
fn bundle_name_nor_app_name_present() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            ..Default::default()
        },
    );
}

#[test]
fn bundle_name_not_present_and_no_app() {
    verify_tag_parse_success(
        "browser=0",
        None,
        TagArgs {
            browser_type: Some(BrowserType::Unknown),
            ..Default::default()
        },
    );
}

#[test]
fn installation_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&iid=98CEC468-9429-4984-AEDE-4F53C6A14869",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            installation_id: "98CEC468-9429-4984-AEDE-4F53C6A14869".into(),
            ..Default::default()
        },
    );
}

#[test]
fn installation_id_contains_non_ascii() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&iid=रहा",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            installation_id: "रहा".into(),
            ..Default::default()
        },
    );
}

#[test]
fn brand_code_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&brand=GOOG",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            brand_code: "GOOG".into(),
            ..Default::default()
        },
    );
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&brand=GOOGLE",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            brand_code: "GOOGLE".into(),
            ..Default::default()
        },
    );
}

#[test]
fn client_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&client=some_partner",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            client_id: "some_partner".into(),
            ..Default::default()
        },
    );
}

#[test]
fn updater_experiment_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&omahaexperiments=experiment%3DgroupA%7Cexpir",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            experiment_labels: "experiment=groupA|expir".into(),
            ..Default::default()
        },
    );
}

#[test]
fn updater_experiment_id_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&omahaexperiments= ",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn updater_experiment_id_encoded_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&omahaexperiments=%20",
        None,
        ErrorCode::GlobalExperimentLabelsCannotBeWhitespace,
    );
}

#[test]
fn app_experiment_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&experiments=experiment%3DgroupA%7Cexpir",
        None,
        TagArgs {
            apps: vec![AppArgs {
                experiment_labels: "experiment=groupA|expir".into(),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_experiment_id_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&experiments= ",
        None,
        ErrorCode::AttributeMustHaveValue,
    );
}

#[test]
fn app_experiment_id_encoded_space_for_value() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&experiments=%20",
        None,
        ErrorCode::AppExperimentLabelsCannotBeWhitespace,
    );
}

#[test]
fn referral_id_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&referral=ABCD123",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            referral_id: "ABCD123".into(),
            ..Default::default()
        },
    );
}

#[test]
fn ap_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&ap=developer",
        None,
        TagArgs {
            apps: vec![AppArgs {
                ap: "developer".into(),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_installer_data_args_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&",
        Some("appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&installerdata=%E0%A4foobar"),
        TagArgs {
            apps: vec![AppArgs {
                encoded_installer_data: "%E0%A4foobar".into(),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn app_installer_data_args_invalid_app_id() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&",
        Some("appguid=E135384F-85A2-4328-B07D-2CF70313D505&installerdata=%E0%A4foobar"),
        ErrorCode::AppInstallerDataAppIdNotFound,
    );
}

#[test]
fn app_installer_data_args_invalid_attribute() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&",
        Some("appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&needsadmin=true&"),
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn installer_data_not_allowed_in_tag() {
    verify_tag_parse_fail(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&appname=TestApp2&needsadmin=true&installerdata=Hello%20World",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn install_data_index_valid() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&installdataindex=foobar",
        None,
        TagArgs {
            apps: vec![AppArgs {
                install_data_index: "foobar".into(),
                ..app(APP_GUID_LOWER)
            }],
            ..Default::default()
        },
    );
}

#[test]
fn browser_type_valid() {
    let pairs = [
        ("0", BrowserType::Unknown),
        ("1", BrowserType::Default),
        ("2", BrowserType::InternetExplorer),
        ("3", BrowserType::Firefox),
        ("4", BrowserType::Chrome),
    ];
    assert_eq!(pairs.len(), usize::try_from(BROWSER_TYPE_MAX).unwrap_or(0));

    for (browser, browser_type) in pairs {
        let tag = format!("appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&browser={browser}");
        verify_tag_parse_success(
            &tag,
            None,
            TagArgs {
                apps: vec![app(APP_GUID_LOWER)],
                browser_type: Some(browser_type),
                ..Default::default()
            },
        );
    }
}

#[test]
fn browser_type_invalid() {
    assert_eq!(
        5, BROWSER_TYPE_MAX,
        "Browser type may have been added. Update the browser_type_valid test \
         and change browser values in tag strings below."
    );

    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&browser=5",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            browser_type: Some(BrowserType::Unknown),
            ..Default::default()
        },
    );

    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&browser=9",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            browser_type: Some(BrowserType::Unknown),
            ..Default::default()
        },
    );
}

#[test]
fn valid_lang() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&lang=en",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            language: "en".into(),
            ..Default::default()
        },
    );
}

// Language must be passed even if not supported. See http://b/1336966.
#[test]
fn unsupported_lang() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&lang=foobar",
        None,
        TagArgs {
            apps: vec![app(APP_GUID_LOWER)],
            language: "foobar".into(),
            ..Default::default()
        },
    );
}

#[test]
fn app_name_specified_twice() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&appname=TestApp&appname=TestApp2&",
        None,
        TagArgs {
            apps: vec![AppArgs {
                app_name: "TestApp2".into(),
                ..app("8617ee50-f91c-4dc1-b937-0969eef59b0b")
            }],
            bundle_name: "TestApp2".into(),
            ..Default::default()
        },
    );
}

#[test]
fn case_insensitive_attribute_names() {
    verify_tag_parse_success(
        "APPguID=8617EE50-F91C-4DC1-B937-0969EEF59B0B&APPNAME=TestApp&",
        None,
        TagArgs {
            apps: vec![AppArgs {
                app_name: "TestApp".into(),
                ..app("8617EE50-F91C-4DC1-B937-0969EEF59B0B")
            }],
            bundle_name: "TestApp".into(),
            ..Default::default()
        },
    );
}

#[test]
fn braces_encoding() {
    verify_tag_parse_success(
        "appguid=%7B8617EE50-F91C-4DC1-B937-0969EEF59B0B%7D&appname=TestApp&",
        None,
        TagArgs {
            apps: vec![AppArgs {
                app_name: "TestApp".into(),
                ..app("{8617EE50-F91C-4DC1-B937-0969EEF59B0B}")
            }],
            bundle_name: "TestApp".into(),
            ..Default::default()
        },
    );
}

//
// Test multiple applications in the extra arguments
//

#[test]
fn multiple_entries_test_not_starting_with_app_id() {
    verify_tag_parse_fail(
        "appname=TestApp&appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&appname=TestApp&appname=false&iid=98CEC468-9429-4984-AEDE-4F53C6A14869&ap=test_ap&usagestats=1&browser=2&",
        None,
        ErrorCode::AppAppIdNotSpecified,
    );
}

// This also tests that the last occurrence of a global extra arg is the one
// that is saved.
#[test]
fn multiple_entries_three_applications() {
    verify_tag_parse_success(
        "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&\
         appname=TestApp&\
         needsadmin=false&\
         iid=98CEC468-9429-4984-AEDE-4F53C6A14869&\
         ap=test_ap&\
         usagestats=1&\
         browser=2&\
         brand=GOOG&\
         client=_some_client&\
         experiments=_experiment_a&\
         untrusteddata=ABCDEFG&\
         referral=A123456789&\
         appguid=5E46DE36-737D-4271-91C1-C062F9FE21D9&\
         appname=TestApp2&\
         needsadmin=true&\
         experiments=_experiment_b&\
         untrusteddata=1234567&\
         iid=98CEC468-9429-4984-AEDE-4F53C6A14869&\
         ap=test_ap2&\
         usagestats=0&\
         browser=3&\
         brand=g00g&\
         client=_different_client&\
         appguid=5F46DE36-737D-4271-91C1-C062F9FE21D9&\
         appname=TestApp3&\
         needsadmin=prefers&",
        Some(
            "appguid=5F46DE36-737D-4271-91C1-C062F9FE21D9&\
             installerdata=installerdata_app3&\
             appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B&\
             installerdata=installerdata_app1",
        ),
        TagArgs {
            bundle_name: "TestApp".into(),
            installation_id: "98CEC468-9429-4984-AEDE-4F53C6A14869".into(),
            brand_code: "g00g".into(),
            client_id: "_different_client".into(),
            referral_id: "A123456789".into(),
            browser_type: Some(BrowserType::Firefox),
            usage_stats_enable: Some(false),
            apps: vec![
                AppArgs {
                    app_name: "TestApp".into(),
                    needs_admin: Some(NeedsAdmin::No),
                    ap: "test_ap".into(),
                    encoded_installer_data: "installerdata_app1".into(),
                    experiment_labels: "_experiment_a".into(),
                    ..app(APP_GUID_LOWER)
                },
                AppArgs {
                    app_name: "TestApp2".into(),
                    needs_admin: Some(NeedsAdmin::Yes),
                    ap: "test_ap2".into(),
                    experiment_labels: "_experiment_b".into(),
                    ..app("5e46de36-737d-4271-91c1-c062f9fe21d9")
                },
                AppArgs {
                    app_name: "TestApp3".into(),
                    needs_admin: Some(NeedsAdmin::Prefers),
                    encoded_installer_data: "installerdata_app3".into(),
                    ..app("5f46de36-737d-4271-91c1-c062f9fe21d9")
                },
            ],
            ..Default::default()
        },
    );
}

#[test]
fn runtime_mode_before_app() {
    verify_tag_parse_fail(
        "runtime=true&appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname1=Hello",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn runtime_mode_after_app() {
    verify_tag_parse_fail(
        "appguid=D0324988-DA8A-49e5-BCE5-925FCD04EAB7&appname1=Hello&runtime=true",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn runtime_mode_incorrect_value() {
    verify_tag_parse_fail(
        "runtime=foo",
        None,
        ErrorCode::GlobalRuntimeModeValueIsInvalid,
    );
}

#[test]
fn runtime_mode_incorrect_needs_admin_value() {
    verify_tag_parse_fail(
        "runtime=true&needsadmin=foo",
        None,
        ErrorCode::RuntimeModeNeedsAdminValueIsInvalid,
    );
}

#[test]
fn runtime_mode_valid() {
    verify_tag_parse_success(
        "runtime=true",
        None,
        TagArgs {
            runtime_mode: Some(RuntimeModeArgs::default()),
            ..Default::default()
        },
    );
}

#[test]
fn runtime_mode_valid_system() {
    verify_tag_parse_success(
        "runtime=true&needsadmin=true",
        None,
        TagArgs {
            runtime_mode: Some(RuntimeModeArgs {
                needs_admin: Some(NeedsAdmin::Yes),
            }),
            ..Default::default()
        },
    );
}

#[test]
fn runtime_mode_valid_user() {
    verify_tag_parse_success(
        "runtime=true&needsadmin=false",
        None,
        TagArgs {
            runtime_mode: Some(RuntimeModeArgs {
                needs_admin: Some(NeedsAdmin::No),
            }),
            ..Default::default()
        },
    );
}

// "etoken" must stay unsupported: a tagged enrollment token can enroll the
// device in an organization the user didn't choose.
#[test]
fn enrollment_token_is_unrecognized() {
    verify_tag_parse_fail(
        "etoken=5d086552-4514-4dfb-8a3e-337024ec35ac",
        None,
        ErrorCode::UnrecognizedName,
    );
}

#[test]
fn browser_type_max_matches_enum_values() {
    // The C++ test checks that kMax is one past the last browser.
    assert_eq!(Some(BrowserType::Chrome), BrowserType::from_value(4));
    assert_eq!(None, BrowserType::from_value(BROWSER_TYPE_MAX));
}

#[test]
fn tag_extractor_advance_it() {
    // Empty binary: the only position is the end.
    assert_eq!(0, advance_it(0, 0, 0));

    // A 5-byte binary.
    assert_eq!(0, advance_it(0, 0, 5));
    assert_eq!(4, advance_it(0, 4, 5));
    assert_eq!(5, advance_it(0, 5, 5));
    assert_eq!(5, advance_it(0, 6, 5));
}

#[test]
fn tag_extractor_check_range() {
    assert!(!check_range(0, 1, 0));

    assert!(!check_range(0, 0, 5));
    assert!(check_range(0, 1, 5));
    assert!(check_range(0, 5, 5));
    assert!(!check_range(0, 6, 5));

    assert!(check_range(2, 3, 5));
    assert!(!check_range(2, 4, 5));

    assert!(!check_range(5, 0, 5));
    assert!(!check_range(5, 1, 5));
}

//
// Tests for the binary tag helpers that do not need a file format. The C++
// expected values come from reading tag.cc, not from the C++ tests.
//

#[test]
fn get_tag_from_tag_string_layout() {
    let tag = get_tag_from_tag_string("ab");
    let mut expected = TAG_MAGIC_UTF8.to_vec();
    expected.extend_from_slice(&[0x00, 0x02, b'a', b'b']);
    assert_eq!(expected, tag);
}

#[test]
fn read_tag_round_trips() {
    let tag = get_tag_from_tag_string("TestTag123");
    assert_eq!("TestTag123", read_tag(&tag));
}

#[test]
fn read_tag_uses_last_signature() {
    let mut buffer = get_tag_from_tag_string("first");
    buffer.extend_from_slice(b"junk");
    buffer.extend_from_slice(&get_tag_from_tag_string("second"));
    assert_eq!("second", read_tag(&buffer));
}

#[test]
fn read_tag_reports_offset() {
    let mut buffer = vec![1, 2, 3];
    buffer.extend_from_slice(&get_tag_from_tag_string("x"));
    assert_eq!(
        ReadTagResult::ValidTag {
            offset: 3,
            data: "x".into(),
        },
        read_tag_and_offset(&buffer)
    );
}

#[test]
fn read_tag_truncated_is_invalid() {
    let mut buffer = TAG_MAGIC_UTF8.to_vec();
    buffer.extend_from_slice(&[0x00, 0x05, b'a', b'b']);
    assert_eq!(
        ReadTagResult::InvalidTag { offset: 0 },
        read_tag_and_offset(&buffer)
    );
    assert_eq!("", read_tag(&buffer));
}

#[test]
fn read_tag_without_signature_is_not_found() {
    assert_eq!(
        ReadTagResult::NoTagFound,
        read_tag_and_offset(b"no tag here")
    );
    assert_eq!("", read_tag(b""));
}

#[test]
fn read_tag_zero_length_is_empty() {
    let mut buffer = TAG_MAGIC_UTF8.to_vec();
    buffer.extend_from_slice(&[0x00, 0x00]);
    assert_eq!("", read_tag(&buffer));
}

#[test]
fn binary_write_tag_contents_rules() {
    let binary = FakeBinary { tag: None };

    // No binary, no contents.
    assert_eq!(None, binary_write_tag_contents(None, "x", 0));

    // An empty tag is allowed and writes only the header.
    assert_eq!(
        Some(get_tag_from_tag_string("")),
        binary_write_tag_contents(Some(&binary), "", 0)
    );

    // Too long, and invalid tags, are refused.
    let too_long = "a".repeat(MAX_TAG_STRING_BYTES + 1);
    assert_eq!(None, binary_write_tag_contents(Some(&binary), &too_long, 0));
    assert_eq!(None, binary_write_tag_contents(Some(&binary), "/", 0));

    // Padding grows the tag to the requested size, and never shrinks it. The
    // tag string is 44 bytes, so the tag is 14 + 44 = 58 bytes.
    let tag_string = "appguid=8617EE50-F91C-4DC1-B937-0969EEF59B0B";
    let plain = get_tag_from_tag_string(tag_string);
    assert_eq!(58, plain.len());
    let padded = binary_write_tag_contents(Some(&binary), tag_string, 70).unwrap_or_default();
    assert_eq!(70, padded.len());
    assert_eq!(&plain[..], &padded[..58]);
    assert!(padded[58..].iter().all(|&b| b == 0));
    let unpadded = binary_write_tag_contents(Some(&binary), tag_string, 10).unwrap_or_default();
    assert_eq!(58, unpadded.len());
    assert_eq!(plain, unpadded);
}

#[test]
fn binary_read_tag_string_uses_binary() {
    let binary = FakeBinary {
        tag: Some(get_tag_from_tag_string("TestTag123")),
    };
    assert_eq!("TestTag123", binary_read_tag_string(Some(&binary)));
    assert_eq!("", binary_read_tag_string(None));
}

#[test]
fn max_binary_tag_size() {
    assert_eq!(8206, crate::tag::DEFAULT_BINARY_TAG_BYTES);
}
