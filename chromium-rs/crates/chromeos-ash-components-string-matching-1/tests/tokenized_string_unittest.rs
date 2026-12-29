// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `tokenized_string_unittest.cc`.

mod common;

use chromeos_ash_components_string_matching_1::tokenized_string::{Mode, TokenizedString};
use common::TestServices;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

// The tokens and their mappings, as "token{start,end}" separated by spaces.
fn get_content(tokenized: &TokenizedString) -> String {
    let mut out = String::new();
    for (i, token) in tokenized.tokens().iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&String::from_utf16(token).unwrap_or_default());
        if let Some(mapping) = tokenized.mappings().get(i) {
            out.push_str(&format!("{{{},{}}}", mapping.start(), mapping.end()));
        }
    }
    out
}

fn camel(text: &str) -> TokenizedString {
    TokenizedString::new(u16s(text), Mode::CamelCase, &TestServices)
}

fn words(text: &str) -> TokenizedString {
    TokenizedString::new(u16s(text), Mode::Words, &TestServices)
}

#[test]
fn empty() {
    let tokens = camel("");
    assert_eq!("", get_content(&tokens));
    let token_words = words("");
    assert_eq!("", get_content(&token_words));
}

#[test]
fn basic() {
    {
        let text = "a";
        assert_eq!("a{0,1}", get_content(&camel(text)));
        assert_eq!("a{0,1}", get_content(&words(text)));
    }
    {
        let text = "ScratchPad";
        assert_eq!("scratch{0,7} pad{7,10}", get_content(&camel(text)));
        assert_eq!("scratchpad{0,10}", get_content(&words(text)));
    }
    {
        let text = "Chess2.0";
        assert_eq!("chess{0,5} 2.0{5,8}", get_content(&camel(text)));
        assert_eq!("chess2.0{0,8}", get_content(&words(text)));
    }
    {
        let text = "Cut the rope";
        assert_eq!("cut{0,3} the{4,7} rope{8,12}", get_content(&camel(text)));
        assert_eq!("cut{0,3} the{4,7} rope{8,12}", get_content(&words(text)));
    }
    {
        let text = "AutoCAD WS";
        assert_eq!("auto{0,4} cad{4,7} ws{8,10}", get_content(&camel(text)));
        assert_eq!("autocad{0,7} ws{8,10}", get_content(&words(text)));
    }
    {
        let text = "Great TweetDeck";
        assert_eq!(
            "great{0,5} tweet{6,11} deck{11,15}",
            get_content(&camel(text))
        );
        assert_eq!("great{0,5} tweetdeck{6,15}", get_content(&words(text)));
    }
    {
        let text = "Draw-It!";
        assert_eq!("draw{0,4} it{5,7}", get_content(&camel(text)));
        assert_eq!("draw-it{0,7}", get_content(&words(text)));
    }
    {
        let text = "Faxing & Signing";
        assert_eq!("faxing{0,6} signing{9,16}", get_content(&camel(text)));
        assert_eq!("faxing{0,6} signing{9,16}", get_content(&words(text)));
    }
    {
        let text = "!@#$%^&*()<<<**>>>";
        assert_eq!("", get_content(&camel(text)));
        assert_eq!("", get_content(&words(text)));
    }
}

#[test]
fn tokenize_words() {
    {
        let text = "?! wi-fi abc@gmail.com?!";
        assert_eq!("wi-fi{3,8} abc@gmail.com{9,22}", get_content(&words(text)));
    }
    {
        let text = "Hello?! \t \u{8}   World! ";
        assert_eq!("hello{0,5} world{14,19}", get_content(&words(text)));
    }
    {
        let text = " ?|! *&";
        assert_eq!("", get_content(&words(text)));
    }
}
