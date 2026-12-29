// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/search_engine_type.h`.
//!
//! The C++ enums are unscoped and are used as integers, so each is a type
//! alias for `i32` with one constant per enumerator.

/// `SearchEngineType`.
pub type SearchEngineType = i32;

pub const SEARCH_ENGINE_UNKNOWN: SearchEngineType = -1;
pub const SEARCH_ENGINE_OTHER: SearchEngineType = 0;
pub const SEARCH_ENGINE_AOL: SearchEngineType = 1;
pub const SEARCH_ENGINE_ASK: SearchEngineType = 2;
pub const SEARCH_ENGINE_ATLAS: SearchEngineType = 3;
pub const SEARCH_ENGINE_AVG: SearchEngineType = 4;
pub const SEARCH_ENGINE_BAIDU: SearchEngineType = 5;
pub const SEARCH_ENGINE_BABYLON: SearchEngineType = 6;
pub const SEARCH_ENGINE_BING: SearchEngineType = 7;
pub const SEARCH_ENGINE_CONDUIT: SearchEngineType = 8;
pub const SEARCH_ENGINE_DAUM: SearchEngineType = 9;
pub const SEARCH_ENGINE_DELFI: SearchEngineType = 10;
pub const SEARCH_ENGINE_DELTA: SearchEngineType = 11;
pub const SEARCH_ENGINE_FUNMOODS: SearchEngineType = 12;
pub const SEARCH_ENGINE_GOO: SearchEngineType = 13;
pub const SEARCH_ENGINE_GOOGLE: SearchEngineType = 14;
pub const SEARCH_ENGINE_IMINENT: SearchEngineType = 15;
pub const SEARCH_ENGINE_IMESH: SearchEngineType = 16;
pub const SEARCH_ENGINE_IN: SearchEngineType = 17;
pub const SEARCH_ENGINE_INCREDIBAR: SearchEngineType = 18;
pub const SEARCH_ENGINE_KVASIR: SearchEngineType = 19;
pub const SEARCH_ENGINE_LIBERO: SearchEngineType = 20;
pub const SEARCH_ENGINE_MAILRU: SearchEngineType = 21;
pub const SEARCH_ENGINE_NAJDI: SearchEngineType = 22;
pub const SEARCH_ENGINE_NATE: SearchEngineType = 23;
pub const SEARCH_ENGINE_NAVER: SearchEngineType = 24;
pub const SEARCH_ENGINE_NETI: SearchEngineType = 25;
pub const SEARCH_ENGINE_NIGMA: SearchEngineType = 26;
pub const SEARCH_ENGINE_OK: SearchEngineType = 27;
pub const SEARCH_ENGINE_ONET: SearchEngineType = 28;
pub const SEARCH_ENGINE_RAMBLER: SearchEngineType = 29;
pub const SEARCH_ENGINE_SAPO: SearchEngineType = 30;
pub const SEARCH_ENGINE_SEARCHNU: SearchEngineType = 31;
pub const SEARCH_ENGINE_SEARCH_RESULTS: SearchEngineType = 32;
pub const SEARCH_ENGINE_SEZNAM: SearchEngineType = 33;
pub const SEARCH_ENGINE_SNAPDO: SearchEngineType = 34;
pub const SEARCH_ENGINE_SOFTONIC: SearchEngineType = 35;
pub const SEARCH_ENGINE_SOGOU: SearchEngineType = 36;
pub const SEARCH_ENGINE_SOSO: SearchEngineType = 37;
pub const SEARCH_ENGINE_SWEETPACKS: SearchEngineType = 38;
pub const SEARCH_ENGINE_TERRA: SearchEngineType = 39;
pub const SEARCH_ENGINE_TUT: SearchEngineType = 40;
pub const SEARCH_ENGINE_VINDEN: SearchEngineType = 41;
pub const SEARCH_ENGINE_VIRGILIO: SearchEngineType = 42;
pub const SEARCH_ENGINE_WALLA: SearchEngineType = 43;
pub const SEARCH_ENGINE_WP: SearchEngineType = 44;
pub const SEARCH_ENGINE_YAHOO: SearchEngineType = 45;
pub const SEARCH_ENGINE_YANDEX: SearchEngineType = 46;
pub const SEARCH_ENGINE_ZOZNAM: SearchEngineType = 47;
pub const SEARCH_ENGINE_360: SearchEngineType = 48;
pub const SEARCH_ENGINE_COCCOC: SearchEngineType = 49;
pub const SEARCH_ENGINE_DUCKDUCKGO: SearchEngineType = 50;
pub const SEARCH_ENGINE_PARSIJOO: SearchEngineType = 51;
pub const SEARCH_ENGINE_QWANT: SearchEngineType = 52;
pub const SEARCH_ENGINE_GIVERO: SearchEngineType = 53;
pub const SEARCH_ENGINE_GMX: SearchEngineType = 54;
pub const SEARCH_ENGINE_INFO_COM: SearchEngineType = 55;
pub const SEARCH_ENGINE_METAGER: SearchEngineType = 56;
pub const SEARCH_ENGINE_OCEANHERO: SearchEngineType = 57;
pub const SEARCH_ENGINE_PRIVACYWALL: SearchEngineType = 58;
pub const SEARCH_ENGINE_ECOSIA: SearchEngineType = 59;
pub const SEARCH_ENGINE_PETALSEARCH: SearchEngineType = 60;
pub const SEARCH_ENGINE_STARTER_PACK_BOOKMARKS: SearchEngineType = 61;
pub const SEARCH_ENGINE_STARTER_PACK_HISTORY: SearchEngineType = 62;
pub const SEARCH_ENGINE_STARTER_PACK_TABS: SearchEngineType = 63;
pub const SEARCH_ENGINE_MOJEEK: SearchEngineType = 64;
pub const SEARCH_ENGINE_PANDASEARCH: SearchEngineType = 65;
pub const SEARCH_ENGINE_PRESEARCH: SearchEngineType = 66;
pub const SEARCH_ENGINE_YEP: SearchEngineType = 67;
pub const SEARCH_ENGINE_NONA: SearchEngineType = 68;
pub const SEARCH_ENGINE_QUENDU: SearchEngineType = 69;
pub const SEARCH_ENGINE_BRAVE: SearchEngineType = 70;
pub const SEARCH_ENGINE_KARMA: SearchEngineType = 71;
pub const SEARCH_ENGINE_YOU: SearchEngineType = 72;
pub const SEARCH_ENGINE_STARTER_PACK_GEMINI: SearchEngineType = 73;
pub const SEARCH_ENGINE_LILO: SearchEngineType = 74;
pub const SEARCH_ENGINE_STARTPAGE: SearchEngineType = 75;
pub const SEARCH_ENGINE_STARTER_PACK_PAGE: SearchEngineType = 76;
pub const SEARCH_ENGINE_MCAFEE: SearchEngineType = 77;
pub const SEARCH_ENGINE_FREESPOKE: SearchEngineType = 78;
pub const SEARCH_ENGINE_KAGI: SearchEngineType = 79;
pub const SEARCH_ENGINE_STARTER_PACK_AI_MODE: SearchEngineType = 80;
pub const SEARCH_ENGINE_YAHOO_JP: SearchEngineType = 81;
pub const SEARCH_ENGINE_PERPLEXITY: SearchEngineType = 82;
pub const SEARCH_ENGINE_MAX: SearchEngineType = 83;

/// `BuiltinEngineType`.
pub type BuiltinEngineType = i32;

pub const KEYWORD_MODE_NON_BUILT_IN: BuiltinEngineType = 0;
pub const KEYWORD_MODE_PREPOPULATED_ENGINE: BuiltinEngineType = 1;
pub const KEYWORD_MODE_STARTER_PACK_BOOKMARKS: BuiltinEngineType = 2;
pub const KEYWORD_MODE_STARTER_PACK_HISTORY: BuiltinEngineType = 3;
pub const KEYWORD_MODE_STARTER_PACK_TABS: BuiltinEngineType = 4;
pub const KEYWORD_MODE_STARTER_PACK_GEMINI: BuiltinEngineType = 5;
pub const KEYWORD_MODE_STARTER_PACK_PAGE: BuiltinEngineType = 6;
pub const KEYWORD_MODE_STARTER_PACK_AI_MODE: BuiltinEngineType = 7;
pub const KEYWORD_MODE_ENGINE_TYPE_MAX: BuiltinEngineType = 8;
