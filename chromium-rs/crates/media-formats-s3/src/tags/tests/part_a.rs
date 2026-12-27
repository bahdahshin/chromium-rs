// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST`s of `media/formats/hls/tags_unittest.cc` from `TagNameIdentity` to
//! `ParseXIFrameStreamInfTag`.

use super::*;
use net_disk_cache_s3::media::formats::hls::tag_name::{
    parse_tag_name, tag_name_to_string, MAX_TAG_NAME, MIN_TAG_NAME,
};
use std::collections::BTreeSet;

#[test]
fn tag_name_identity() {
    let mut names = BTreeSet::new();
    for name in MIN_TAG_NAME..=MAX_TAG_NAME {
        let name_str = tag_name_to_string(name).expect("every name in the range has a string");
        // Name must be unique.
        assert!(names.insert(name_str), "{name_str}");
        // Name must parse to the original constant.
        assert_eq!(parse_tag_name(name_str), Some(name));
    }
}

#[test]
fn parse_m3u_tag() {
    run_tag_identification(M3uTag::NAME.to_tag_name(), "#EXTM3U\n", None);
    run_empty_tag_test(M3uTag::NAME.to_tag_name(), |tag| {
        M3uTag::parse(tag).map(|_| ())
    });
}

#[test]
fn parse_x_define_tag() {
    let name = XDefineTag::NAME.to_tag_name();
    run_tag_identification(
        name,
        "#EXT-X-DEFINE:NAME=\"FOO\",VALUE=\"Bar\",\n",
        Some("NAME=\"FOO\",VALUE=\"Bar\","),
    );

    // Test some valid inputs.
    let result = expect_ok(XDefineTag::parse(item(
        name,
        Some(r#"NAME="Foo",VALUE="bar","#),
    )));
    assert_eq!(result.name.name(), "Foo".as_bytes());
    assert_eq!(result.value, Some("bar".as_bytes()));

    let result = expect_ok(XDefineTag::parse(item(
        name,
        Some(r#"VALUE="90/12#%)(zx./",NAME="Hello12_-""#),
    )));
    assert_eq!(result.name.name(), "Hello12_-".as_bytes());
    assert_eq!(result.value, Some("90/12#%)(zx./".as_bytes()));

    let result = expect_ok(XDefineTag::parse(item(name, Some(r#"IMPORT="-F90_Baz""#))));
    assert_eq!(result.name.name(), "-F90_Baz".as_bytes());
    assert_eq!(result.value, None);

    // IMPORT and VALUE are not currently considered an error.
    let result = expect_ok(XDefineTag::parse(item(
        name,
        Some(r#"IMPORT="F00_Bar",VALUE="Test""#),
    )));
    assert_eq!(result.name.name(), "F00_Bar".as_bytes());
    assert_eq!(result.value, None);

    // NAME with empty value is allowed.
    let result = expect_ok(XDefineTag::parse(item(
        name,
        Some(r#"NAME="HELLO",VALUE="""#),
    )));
    assert_eq!(result.name.name(), "HELLO".as_bytes());
    assert_eq!(result.value, Some("".as_bytes()));

    // Empty content is not allowed.
    expect_err(
        XDefineTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
    expect_err(
        XDefineTag::parse(item(name, Some(""))),
        ParseStatusCode::MissingDefineAttribute,
    );

    // NAME and IMPORT are NOT allowed.
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME="Foo",IMPORT="Foo""#))),
        ParseStatusCode::ConflictingDefineTags,
    );

    // Name without VALUE is NOT allowed.
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME="Foo","#))),
        ParseStatusCode::MissingDefineAttribute,
    );

    // Empty NAME is not allowed.
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME="",VALUE="Foo""#))),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // Empty IMPORT is not allowed.
    expect_err(
        XDefineTag::parse(item(name, Some(r#"IMPORT="""#))),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // Non-valid NAME is not allowed.
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME=".FOO",VALUE="Foo""#))),
        ParseStatusCode::MalformedVariableName,
    );
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME="F++OO",VALUE="Foo""#))),
        ParseStatusCode::MalformedVariableName,
    );
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME=" FOO",VALUE="Foo""#))),
        ParseStatusCode::MalformedVariableName,
    );
    expect_err(
        XDefineTag::parse(item(name, Some(r#"NAME="FOO ",VALUE="Foo""#))),
        ParseStatusCode::MalformedVariableName,
    );
}

#[test]
fn parse_x_independent_segments_tag() {
    let name = XIndependentSegmentsTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-INDEPENDENT-SEGMENTS\n", None);
    run_empty_tag_test(name, |tag| XIndependentSegmentsTag::parse(tag).map(|_| ()));
}

#[test]
fn parse_x_start_tag() {
    run_tag_identification(
        CommonTagName::XStart.to_tag_name(),
        "#EXT-X-START:TIME-OFFSET=30,PRECISE=YES\n",
        Some("TIME-OFFSET=30,PRECISE=YES"),
    );
    run_tag_identification(
        XStartTag::NAME.to_tag_name(),
        "#EXT-X-START:TIME-OFFSET=5.0,PRECISE=YES\n",
        Some("TIME-OFFSET=5.0,PRECISE=YES"),
    );

    let name = XStartTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();

    expect_err(
        XStartTag::parse(
            item(name, Some("TIME-OFFSET=5.0,PRECISE=MALFORMED")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::InvalidStartAttribute,
    );
    expect_err(
        XStartTag::parse(
            item(name, Some("TIME-OFFSET=NOT_A_NUMBER")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::FailedToParseDecimalFloatingPoint,
    );
    expect_err(
        XStartTag::parse(item(name, Some("PRECISE=YES")), &dict, &mut subs),
        ParseStatusCode::MissingStartAttribute,
    );

    {
        let result = expect_ok(XStartTag::parse(
            item(name, Some("TIME-OFFSET=0.0,PRECISE=YES")),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.time_offset, 0.0);
        assert!(result.precise);
    }

    {
        let result = expect_ok(XStartTag::parse(
            item(name, Some("TIME-OFFSET=3.5")),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.time_offset, 3.5);
        assert!(!result.precise);
    }

    {
        let result = expect_ok(XStartTag::parse(
            item(name, Some("TIME-OFFSET=10.0,PRECISE=NO")),
            &dict,
            &mut subs,
        ));
        assert_eq!(result.time_offset, 10.0);
        assert!(!result.precise);
    }
}

#[test]
fn parse_x_version_tag() {
    let name = XVersionTag::NAME.to_tag_name();
    run_tag_identification(name, "#EXT-X-VERSION:123\n", Some("123"));

    // Test valid versions.
    for version in 1..=10 {
        let text = version.to_string();
        let result = expect_ok(XVersionTag::parse(item(name, Some(text.as_str()))));
        assert_eq!(result.version, version);
    }

    // While unsupported playlist versions are rejected, that's NOT the
    // responsibility of this tag parsing function. The playlist should be
    // rejected at a higher level.
    let result = expect_ok(XVersionTag::parse(item(name, Some("99999"))));
    assert_eq!(result.version, 99999);

    // Test invalid versions.
    expect_err(
        XVersionTag::parse(item(name, None)),
        ParseStatusCode::NoTagBody,
    );
    expect_err(
        XVersionTag::parse(item(name, Some(""))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        XVersionTag::parse(item(name, Some("0"))),
        ParseStatusCode::InvalidPlaylistVersion,
    );
    expect_err(
        XVersionTag::parse(item(name, Some("-1"))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        XVersionTag::parse(item(name, Some("1.0"))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        XVersionTag::parse(item(name, Some("asdf"))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
    expect_err(
        XVersionTag::parse(item(name, Some("  1 "))),
        ParseStatusCode::FailedToParseDecimalInteger,
    );
}

#[test]
fn parse_x_content_steering_tag() {
    run_tag_identification(
        MultivariantPlaylistTagName::XContentSteering.to_tag_name(),
        "#EXT-X-CONTENT-STEERING:SERVER-URI=\"https://google.com/\
         manifest.json\"\n",
        Some("SERVER-URI=\"https://google.com/manifest.json\""),
    );
    run_tag_identification(
        XContentSteeringTag::NAME.to_tag_name(),
        "#EXT-X-CONTENT-STEERING:SERVER-URI=\"http://example.com/\
         manifest\",PATHWAY-ID=\"pathway1\"\n",
        Some("SERVER-URI=\"http://example.com/manifest\",PATHWAY-ID=\"pathway1\""),
    );

    let name = XContentSteeringTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();

    expect_err(
        XContentSteeringTag::parse(
            item(
                name,
                Some("SERVER-URI=\"http://example.com/manifest\",PATHWAY-ID=MALFORMED"),
            ),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        XContentSteeringTag::parse(
            item(name, Some("SERVER-URI=NOT_A_QUOTED_STRING")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        XContentSteeringTag::parse(
            item(name, Some("PATHWAY-ID=\"pathway1\"")),
            &dict,
            &mut subs,
        ),
        ParseStatusCode::MissingContentSteeringAttribute,
    );

    {
        let result = expect_ok(XContentSteeringTag::parse(
            item(name, Some("SERVER-URI=\"http://example.com/manifest\"")),
            &dict,
            &mut subs,
        ));
        assert_eq!(
            result.server_uri.str(),
            "http://example.com/manifest".as_bytes()
        );
        assert!(result.pathway_id.is_none());
    }

    {
        let result = expect_ok(XContentSteeringTag::parse(
            item(
                name,
                Some("SERVER-URI=\"http://example.com/manifest\",PATHWAY-ID=\"pathway1\""),
            ),
            &dict,
            &mut subs,
        ));
        assert_eq!(
            result.server_uri.str(),
            "http://example.com/manifest".as_bytes()
        );
        assert_eq!(
            result.pathway_id.as_ref().map(|id| id.str()),
            Some("pathway1".as_bytes())
        );
    }
}

#[test]
fn parse_x_i_frame_stream_inf_tag() {
    run_tag_identification(
        MultivariantPlaylistTagName::XIFrameStreamInf.to_tag_name(),
        "#EXT-X-I-FRAME-STREAM-INF:URI=\"foo.m3u8\",BANDWIDTH=1000\n",
        Some("URI=\"foo.m3u8\",BANDWIDTH=1000"),
    );
    run_tag_identification(
        XIFrameStreamInfTag::NAME.to_tag_name(),
        "#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=128000,URI=\"iframe_playlist.\
         m3u8\"\n",
        Some("BANDWIDTH=128000,URI=\"iframe_playlist.m3u8\""),
    );

    let name = XIFrameStreamInfTag::NAME.to_tag_name();
    let dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    let util = TestMimeUtil;

    expect_err(
        XIFrameStreamInfTag::parse(
            item(
                name,
                Some("BANDWIDTH=128000,URI=\"iframe_playlist.m3u8\",AUDIO=\"audio\"\n"),
            ),
            &dict,
            &mut subs,
            &util,
        ),
        ParseStatusCode::InvalidIFrameStreamInfAttribute,
    );
    expect_err(
        XIFrameStreamInfTag::parse(
            item(name, Some("BANDWIDTH=128000")),
            &dict,
            &mut subs,
            &util,
        ),
        ParseStatusCode::MissingIFrameStreamInfAttribute,
    );

    {
        let result = expect_ok(XIFrameStreamInfTag::parse(
            item(name, Some("BANDWIDTH=128000,URI=\"iframe_playlist.m3u8\"")),
            &dict,
            &mut subs,
            &util,
        ));
        assert_eq!(result.bandwidth, 128000);
        assert_eq!(result.uri.str(), "iframe_playlist.m3u8".as_bytes());
    }

    {
        let result = expect_ok(XIFrameStreamInfTag::parse(
            item(
                name,
                Some(
                    "BANDWIDTH=256000,URI=\"another_iframe_playlist.m3u8\",\
                     AVERAGE-BANDWIDTH=240000",
                ),
            ),
            &dict,
            &mut subs,
            &util,
        ));
        assert_eq!(result.bandwidth, 256000);
        assert_eq!(result.uri.str(), "another_iframe_playlist.m3u8".as_bytes());
        assert_eq!(result.average_bandwidth, Some(240000));
    }

    {
        let result = expect_ok(XIFrameStreamInfTag::parse(
            item(
                name,
                Some(
                    "BANDWIDTH=512000,URI=\"third_iframe_playlist.m3u8\",\
                     SCORE=9.5,CODECS=\"avc1.64001f\"",
                ),
            ),
            &dict,
            &mut subs,
            &util,
        ));
        assert_eq!(result.bandwidth, 512000);
        assert_eq!(result.uri.str(), "third_iframe_playlist.m3u8".as_bytes());
        assert_eq!(result.score, Some(9.5));
        assert_eq!(
            result.codecs.as_deref(),
            Some(&["avc1.64001f".to_owned()][..])
        );
    }

    {
        let result = expect_ok(XIFrameStreamInfTag::parse(
            item(
                name,
                Some(
                    "BANDWIDTH=512000,URI=\"third_iframe_playlist.m3u8\",\
                     SCORE=9.5,CODECS=\"avc1.64001f,vp9,hevc\"",
                ),
            ),
            &dict,
            &mut subs,
            &util,
        ));
        assert_eq!(result.bandwidth, 512000);
        assert_eq!(result.uri.str(), "third_iframe_playlist.m3u8".as_bytes());
        assert_eq!(result.score, Some(9.5));
        assert_eq!(
            result.codecs.as_deref(),
            Some(
                &[
                    "avc1.64001f".to_owned(),
                    "vp9".to_owned(),
                    "hevc".to_owned()
                ][..]
            )
        );
    }

    {
        let result = expect_ok(XIFrameStreamInfTag::parse(
            item(
                name,
                Some(
                    "BANDWIDTH=640000,URI=\"fourth_iframe_playlist.m3u8\",\
                     RESOLUTION=1280x720",
                ),
            ),
            &dict,
            &mut subs,
            &util,
        ));
        assert_eq!(result.bandwidth, 640000);
        assert_eq!(result.uri.str(), "fourth_iframe_playlist.m3u8".as_bytes());
        let resolution = result.resolution.expect("a resolution");
        assert_eq!(resolution.width, 1280);
        assert_eq!(resolution.height, 720);
    }
}
