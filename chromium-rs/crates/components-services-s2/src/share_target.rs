// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/share_target.{h,cc}`.
//! See the Web Share Target level 2 specification.

use chromium_base::value::{Dict, List, Value};
use url_s2::gurl::GURL;

/// `apps::ShareTarget::Files`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub name: String,
    pub accept: Vec<String>,
}

impl Files {
    /// `ShareTarget::Files::AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert("name".to_owned(), Value::String(self.name.clone()));
        let accept_json: List = self
            .accept
            .iter()
            .map(|entry| Value::String(entry.clone()))
            .collect();
        root.insert("accept".to_owned(), Value::List(accept_json));
        Value::Dict(root)
    }
}

/// `apps::ShareTarget::Params`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Params {
    pub title: String,
    pub text: String,
    pub url: String,
    pub files: Vec<Files>,
}

impl Params {
    /// `ShareTarget::Params::AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert("title".to_owned(), Value::String(self.title.clone()));
        root.insert("text".to_owned(), Value::String(self.text.clone()));
        root.insert("url".to_owned(), Value::String(self.url.clone()));
        let files_json: List = self.files.iter().map(Files::as_debug_value).collect();
        root.insert("files".to_owned(), Value::List(files_json));
        Value::Dict(root)
    }
}

/// `apps::ShareTarget::Method`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Get,
    Post,
}

/// `apps::ShareTarget::Enctype`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Enctype {
    #[default]
    FormUrlEncoded,
    MultipartFormData,
}

/// `apps::ShareTarget`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShareTarget {
    pub action: GURL,
    pub method: Method,
    pub enctype: Enctype,
    pub params: Params,
}

impl ShareTarget {
    /// `ShareTarget::MethodToString`.
    pub fn method_to_string(method: Method) -> &'static str {
        match method {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }

    /// `ShareTarget::EnctypeToString`.
    pub fn enctype_to_string(enctype: Enctype) -> &'static str {
        match enctype {
            Enctype::FormUrlEncoded => "application/x-www-form-urlencoded",
            Enctype::MultipartFormData => "multipart/form-data",
        }
    }

    /// `ShareTarget::AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        // The canonical spec of a GURL is ASCII, so the conversion is exact.
        root.insert(
            "action".to_owned(),
            Value::String(String::from_utf8_lossy(self.action.spec()).into_owned()),
        );
        root.insert(
            "method".to_owned(),
            Value::String(Self::method_to_string(self.method).to_owned()),
        );
        root.insert(
            "enctype".to_owned(),
            Value::String(Self::enctype_to_string(self.enctype).to_owned()),
        );
        root.insert("params".to_owned(), self.params.as_debug_value());
        Value::Dict(root)
    }
}
