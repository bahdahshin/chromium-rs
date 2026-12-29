// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `TEST(HlsTagsTest, ParseXMediaTag)` of `media/formats/hls/tags_unittest.cc`.

use super::*;
use media_formats_s2::types::InstreamIdType;

/// The checks that the C++ test repeats for a rendition with no URI, language,
/// stable ID, instream ID, characteristics or channels, and no flags set.
#[track_caller]
fn expect_plain(tag: &XMediaTag, ty: MediaType, group: &str, name: &str) {
    assert_eq!(tag.r#type, ty);
    assert!(tag.uri.is_none());
    assert_eq!(tag.group_id.str(), group.as_bytes());
    assert!(tag.language.is_none());
    assert!(tag.associated_language.is_none());
    assert_eq!(tag.name.str(), name.as_bytes());
    assert!(tag.stable_rendition_id.is_none());
    assert!(!tag.is_default);
    assert!(!tag.autoselect);
    assert!(!tag.forced);
    assert!(tag.instream_id.is_none());
    assert!(tag.characteristics.is_empty());
    assert!(tag.channels.is_none());
}

#[test]
fn parse_x_media_tag() {
    run_tag_identification(
        MultivariantPlaylistTagName::XMedia.to_tag_name(),
        "#EXT-X-MEDIA:TYPE=VIDEO,URI=\"foo.m3u8\",GROUP-ID=\"HD\",NAME=\"Foo \
         HD\"\n",
        Some("TYPE=VIDEO,URI=\"foo.m3u8\",GROUP-ID=\"HD\",NAME=\"Foo HD\""),
    );

    let name = XMediaTag::NAME.to_tag_name();
    let mut dict = create_basic_dictionary();
    let mut subs = SubstitutionBuffer::new();
    assert!(dict.insert(create_var_name("TYPE"), b"AUDIO".to_vec()));
    assert!(dict.insert(create_var_name("YEAH"), b"{$YES}".to_vec()));
    assert!(dict.insert(create_var_name("SRVC"), b"SERVICE".to_vec()));

    let parse = |content: Option<&str>, subs: &mut SubstitutionBuffer| {
        XMediaTag::parse(item(name, content), &dict, subs)
    };

    expect_err(parse(None, &mut subs), ParseStatusCode::NoTagBody);
    expect_err(
        parse(Some(""), &mut subs),
        ParseStatusCode::MissingMediaAttribute,
    );
    expect_err(
        parse(Some("123"), &mut subs),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(Some("Foobar"), &mut subs),
        ParseStatusCode::MalformedAttributeList,
    );

    // TYPE attribute is required.
    expect_err(
        parse(Some("GROUP-ID=\"group\",NAME=\"name\""), &mut subs),
        ParseStatusCode::MissingMediaAttribute,
    );
    expect_err(
        parse(
            Some("TYPE=FAKE,GROUP-ID=\"group\",NAME=\"name\""),
            &mut subs,
        ),
        ParseStatusCode::InvalidMediaAttribute,
    );
    expect_err(
        parse(
            Some("TYPE={$TYPE},GROUP-ID=\"group\",NAME=\"name\""),
            &mut subs,
        ),
        ParseStatusCode::InvalidMediaAttribute,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\""),
        &mut subs,
    ));
    expect_plain(&result, MediaType::Audio, "group", "name");

    let result = expect_ok(parse(
        Some("TYPE=VIDEO,GROUP-ID=\"group\",NAME=\"name\""),
        &mut subs,
    ));
    expect_plain(&result, MediaType::Video, "group", "name");

    // The URI attribute is REQUIRED if TYPE=SUBTITLES.
    expect_err(
        parse(
            Some("TYPE=SUBTITLES,GROUP-ID=\"group\",NAME=\"name\""),
            &mut subs,
        ),
        ParseStatusCode::MissingMediaAttribute,
    );
    let result = expect_ok(parse(
        Some("TYPE=SUBTITLES,GROUP-ID=\"group\",NAME=\"name\",URI=\"foo.m3u8\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Subtitles);
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("foo.m3u8".as_bytes())
    );
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The URI attribute MUST NOT be present if TYPE=CLOSED-CAPTIONS.
    expect_err(
        parse(
            Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\",INSTREAM-ID=\"CC1\",URI=\"foo.m3u8\""),
            &mut subs,
        ),
        ParseStatusCode::MissingMediaAttribute,
    );

    // The URI attribute must be a valid quoted-string.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",URI=foo"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",URI=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",URI=\"{$EMPTY}\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",URI=\"foo.m3u8\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("foo.m3u8".as_bytes())
    );
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The URI attribute is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",URI=\"{$FOO}.m3u8\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("bar.m3u8".as_bytes())
    );
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The GROUP-ID attribute is REQUIRED, and must be a valid quoted-string.
    expect_err(
        parse(Some("TYPE=AUDIO,NAME=\"name\""), &mut subs),
        ParseStatusCode::MissingMediaAttribute,
    );
    expect_err(
        parse(Some("TYPE=AUDIO,GROUP-ID=foo,NAME=\"name\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("TYPE=AUDIO,GROUP-ID=\"\",NAME=\"name\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"{$EMPTY}\",NAME=\"name\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // The GROUP-ID attribute is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"foo{$FOO}\",NAME=\"name\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "foobar".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The LANGUAGE attribute must be a valid quoted-string.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=foo"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=\"{$EMPTY}\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=\"en\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert_eq!(
        result.language.as_ref().map(|lang| lang.str()),
        Some("en".as_bytes())
    );
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The LANGUAGE attribute is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=\"{$FOO}\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert_eq!(
        result.language.as_ref().map(|lang| lang.str()),
        Some("bar".as_bytes())
    );
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The ASSOC-LANGUAGE attribute must be a valid quoted-string.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",ASSOC-LANGUAGE=foo"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",ASSOC-LANGUAGE=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",ASSOC-LANGUAGE=\"{$EMPTY}\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",ASSOC-LANGUAGE=\"en\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert_eq!(
        result.associated_language.as_ref().map(|lang| lang.str()),
        Some("en".as_bytes())
    );
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The ASSOC-LANGUAGE attribute is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",ASSOC-LANGUAGE=\"{$FOO}\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert_eq!(
        result.associated_language.as_ref().map(|lang| lang.str()),
        Some("bar".as_bytes())
    );
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // LANGUAGE and ASSOC-LANGUAGE are not mutually exclusive.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",LANGUAGE=\"foo\",ASSOC-LANGUAGE=\"bar\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert_eq!(
        result.language.as_ref().map(|lang| lang.str()),
        Some("foo".as_bytes())
    );
    assert_eq!(
        result.associated_language.as_ref().map(|lang| lang.str()),
        Some("bar".as_bytes())
    );
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The NAME attribute is REQUIRED, and must be a valid quoted-string.
    expect_err(
        parse(Some("TYPE=AUDIO,GROUP-ID=\"group\""), &mut subs),
        ParseStatusCode::MissingMediaAttribute,
    );
    expect_err(
        parse(Some("TYPE=AUDIO,NAME=foo,GROUP-ID=\"group\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(Some("TYPE=AUDIO,NAME=\"\",GROUP-ID=\"group\""), &mut subs),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,NAME=\"{$EMPTY}\",GROUP-ID=\"group\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );

    // NAME is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"foo{$FOO}\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "foobar".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The STABLE-RENDITION-ID attribute must be a valid quoted-string containing
    // a valid StableId.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE- RENDITION-ID=FOO"),
            &mut subs,
        ),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE-RENDITION-ID=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE-RENDITION-ID=\"{$EMPTY}\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE-RENDITION-ID=\" *\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseStableId,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE-RENDITION-ID=\"abcABC123+/=.-_\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    let stable = result.stable_rendition_id.as_ref().expect("a stable ID");
    assert_eq!(stable.as_str(), "abcABC123+/=.-_");
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // STABLE-RENDITION-ID is subject to variable substitution.
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",STABLE-RENDITION-ID=\"foo{$FOO}\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    let stable = result.stable_rendition_id.as_ref().expect("a stable ID");
    assert_eq!(stable.as_str(), "foobar");
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The DEFAULT attribute must equal 'YES' to evaluate as true. Other values
    // are ignored, and it is not subject to variable substitution.
    for x in ["FOO", "Y", "{$YEAH}", "NO"] {
        let result = expect_ok(parse(
            Some(&format!(
                "TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",DEFAULT={x}"
            )),
            &mut subs,
        ));
        expect_plain(&result, MediaType::Audio, "group", "name");
    }

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",DEFAULT=YES"),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(result.is_default);
    // DEFAULT=YES implies AUTOSELECT=YES.
    assert!(result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The AUTOSELECT attribute must equal 'YES' to evaluate as true. Other values
    // are ignored, and it is not subject to variable substitution.
    for x in ["FOO", "Y", "{$YEAH}", "NO"] {
        let result = expect_ok(parse(
            Some(&format!(
                "TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",AUTOSELECT={x}"
            )),
            &mut subs,
        ));
        expect_plain(&result, MediaType::Audio, "group", "name");
    }

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",AUTOSELECT=YES"),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // If DEFAULT=YES, then AUTOSELECT must be YES if present.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",DEFAULT=YES,AUTOSELECT=NO"),
            &mut subs,
        ),
        ParseStatusCode::ConflictingMediaAttributes,
    );
    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",DEFAULT=YES,AUTOSELECT=YES"),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(result.is_default);
    assert!(result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The FORCED attribute may only appear when TYPE=SUBTITLES.
    expect_err(
        parse(
            Some("TYPE=AUDIO,URI=\"foo.m3u8\",GROUP-ID=\"group\",NAME=\"name\",FORCED=YES"),
            &mut subs,
        ),
        ParseStatusCode::ConflictingMediaAttributes,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,URI=\"foo.m3u8\",GROUP-ID=\"group\",NAME=\"name\",FORCED=NO"),
            &mut subs,
        ),
        ParseStatusCode::ConflictingMediaAttributes,
    );

    // The FORCED attribute must equal 'YES' to evaluate as true. Other values are
    // ignored, and it is not subject to variable substitution.
    for x in ["FOO", "Y", "{$YEAH}", "NO"] {
        let result = expect_ok(parse(
            Some(&format!(
                "TYPE=SUBTITLES,URI=\"foo.m3u8\",GROUP-ID=\"group\",NAME=\"name\",FORCED={x}"
            )),
            &mut subs,
        ));
        assert_eq!(result.r#type, MediaType::Subtitles);
        assert_eq!(
            result.uri.as_ref().map(|uri| uri.str()),
            Some("foo.m3u8".as_bytes())
        );
        assert_eq!(result.group_id.str(), "group".as_bytes());
        assert!(result.language.is_none());
        assert!(result.associated_language.is_none());
        assert_eq!(result.name.str(), "name".as_bytes());
        assert!(result.stable_rendition_id.is_none());
        assert!(!result.is_default);
        assert!(!result.autoselect);
        assert!(!result.forced);
        assert!(result.instream_id.is_none());
        assert!(result.characteristics.is_empty());
        assert!(result.channels.is_none());
    }

    let result = expect_ok(parse(
        Some("TYPE=SUBTITLES,URI=\"foo.m3u8\",GROUP-ID=\"group\",NAME=\"name\",FORCED=YES"),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Subtitles);
    assert_eq!(
        result.uri.as_ref().map(|uri| uri.str()),
        Some("foo.m3u8".as_bytes())
    );
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(result.forced);
    assert!(result.instream_id.is_none());
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // INSTREAM-ID is REQUIRED when TYPE=CLOSED-CAPTIONS, and MUST NOT appear for
    // any other type.
    for x in ["AUDIO", "VIDEO", "SUBTITLES"] {
        expect_err(
            parse(
                Some(&format!(
                    "TYPE={x},URI=\"foo.m3u8\",GROUP-ID=\"group\",NAME=\"name\",INSTREAM-ID=\"CC1\""
                )),
                &mut subs,
            ),
            ParseStatusCode::ConflictingMediaAttributes,
        );
    }

    expect_err(
        parse(
            Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\""),
            &mut subs,
        ),
        ParseStatusCode::MissingMediaAttribute,
    );
    let result = expect_ok(parse(
        Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\",INSTREAM-ID=\"CC1\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::ClosedCaptions);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    let instream = result.instream_id.expect("an instream ID");
    assert_eq!(instream.get_type(), InstreamIdType::Cc);
    assert_eq!(instream.get_number(), 1);
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // INSTREAM-ID must be a valid quoted-string containing an InstreamId, and is
    // subject to variable substitution.
    expect_err(
        parse(
            Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\"INSTREAM-ID=CC1"),
            &mut subs,
        ),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(
            Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\"INSTREAM-ID=\"FOO\""),
            &mut subs,
        ),
        ParseStatusCode::MalformedAttributeList,
    );
    expect_err(
        parse(
            Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\"INSTREAM-ID=\"SERVICE99\""),
            &mut subs,
        ),
        ParseStatusCode::MalformedAttributeList,
    );
    let result = expect_ok(parse(
        Some("TYPE=CLOSED-CAPTIONS,GROUP-ID=\"group\",NAME=\"name\",INSTREAM-ID=\"{$SRVC}32\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::ClosedCaptions);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    let instream = result.instream_id.expect("an instream ID");
    assert_eq!(instream.get_type(), InstreamIdType::Service);
    assert_eq!(instream.get_number(), 32);
    assert!(result.characteristics.is_empty());
    assert!(result.channels.is_none());

    // The CHARACTERISTICS attribute must be a quoted-string containing a sequence
    // of media characteristics tags It may not be empty, and is subject to
    // variable substitution.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHARACTERISTICS=foo"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHARACTERISTICS=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHARACTERISTICS=\"foo,bar,baz\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert_eq!(result.characteristics, ["foo", "bar", "baz"]);
    assert!(result.channels.is_none());

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHARACTERISTICS=\"{$FOO},{$BAR}\""),
        &mut subs,
    ));
    assert_eq!(result.r#type, MediaType::Audio);
    assert!(result.uri.is_none());
    assert_eq!(result.group_id.str(), "group".as_bytes());
    assert!(result.language.is_none());
    assert!(result.associated_language.is_none());
    assert_eq!(result.name.str(), "name".as_bytes());
    assert!(result.stable_rendition_id.is_none());
    assert!(!result.is_default);
    assert!(!result.autoselect);
    assert!(!result.forced);
    assert!(result.instream_id.is_none());
    assert_eq!(result.characteristics, ["bar", "baz"]);
    assert!(result.channels.is_none());

    // The CHANNELS tag must be a non-empty quoted-string, and is subject to
    // variable substitution. The only parameters that are recognized are for
    // audio.
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=foo"),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseQuotedString,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"foo\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseAudioChannels,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1/foo\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseAudioChannels,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1/FOO,,BAR\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseAudioChannels,
    );
    expect_err(
        parse(
            Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1/{$FOO}\""),
            &mut subs,
        ),
        ParseStatusCode::FailedToParseAudioChannels,
    );

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1\""),
        &mut subs,
    ));
    expect_plain_with_channels(&result, "group", "name");
    let channels = result.channels.as_ref().expect("channels");
    assert_eq!(channels.get_max_channels(), 1);
    assert!(channels.get_audio_coding_identifiers().is_empty());

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1/FOO,BAR,-\""),
        &mut subs,
    ));
    expect_plain_with_channels(&result, "group", "name");
    let channels = result.channels.as_ref().expect("channels");
    assert_eq!(channels.get_max_channels(), 1);
    assert_eq!(channels.get_audio_coding_identifiers(), ["FOO", "BAR", "-"]);

    let result = expect_ok(parse(
        Some("TYPE=AUDIO,GROUP-ID=\"group\",NAME=\"name\",CHANNELS=\"1/FOO,{$SRVC},-\""),
        &mut subs,
    ));
    expect_plain_with_channels(&result, "group", "name");
    let channels = result.channels.as_ref().expect("channels");
    assert_eq!(channels.get_max_channels(), 1);
    assert_eq!(
        channels.get_audio_coding_identifiers(),
        ["FOO", "SERVICE", "-"]
    );
}

/// The checks of the C++ test for a rendition with only CHANNELS set.
#[track_caller]
fn expect_plain_with_channels(tag: &XMediaTag, group: &str, name: &str) {
    assert_eq!(tag.r#type, MediaType::Audio);
    assert!(tag.uri.is_none());
    assert_eq!(tag.group_id.str(), group.as_bytes());
    assert!(tag.language.is_none());
    assert!(tag.associated_language.is_none());
    assert_eq!(tag.name.str(), name.as_bytes());
    assert!(tag.stable_rendition_id.is_none());
    assert!(!tag.is_default);
    assert!(!tag.autoselect);
    assert!(!tag.forced);
    assert!(tag.instream_id.is_none());
    assert!(tag.characteristics.is_empty());
    assert!(tag.channels.is_some());
}
