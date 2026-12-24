// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Argument names used in metainstaller tags. Port of `tag_internal.h`.

// LINT.IfChange(TagArgs)
// The name of the bundle being installed. If not specified, the first app's
// appname is used.
pub const TAG_ARG_BUNDLE_NAME: &str = "bundlename";

// The language of the product the user is installing.
pub const TAG_ARG_LANGUAGE: &str = "lang";

// Flag denoting that the user is flighting a new test feature.
pub const TAG_ARG_FLIGHTING: &str = "flighting";

// Flag denoting that the user has agreed to provide usage stats, crashreports
// etc.
pub const TAG_ARG_USAGE_STATS: &str = "usagestats";

// A unique value for this installation session. It can be used to follow the
// progress from the website to installation completion.
pub const TAG_ARG_INSTALLATION_ID: &str = "iid";

// The brand code used for branding. This value sets the initial brand for the
// updater and the client app. If a brand value already exists on the system,
// the new brand value is ignored.
pub const TAG_ARG_BRAND_CODE: &str = "brand";

// The Client ID used for branding. If a client value already exists on the
// system, it should be ignored. This value is used to set the initial client
// for the updater and the client app.
pub const TAG_ARG_CLIENT_ID: &str = "client";

// A set of experiment labels used to track installs that are included in
// experiments. Use "experiments" for per-app arguments; use "omahaexperiments"
// for updater-specific labels.
pub const APP_ARG_EXPERIMENT_LABELS: &str = "experiments";
pub const TAG_ARG_OMAHA_EXPERIMENT_LABELS: &str = "omahaexperiments";

// A referral ID used for tracking referrals.
pub const TAG_ARG_REFERRAL_ID: &str = "referral";

// Tells the updater what ap value to set in the registry.
pub const APP_ARG_ADDITIONAL_PARAMETERS: &str = "ap";

// Indicates which browser to restart on successful install.
pub const TAG_ARG_BROWSER_TYPE: &str = "browser";

// Runtime Mode: "runtime" argument in the tag tells the updater to install
// itself and stay on the system without any associated application for at least
// `kMaxServerStartsBeforeFirstReg` wakes. Example: "runtime=true&needsadmin=true".
pub const TAG_ARG_RUNTIME_MODE: &str = "runtime";

// The list of arguments that are needed for a meta-installer, to indicate which
// application is being installed. These are stamped inside the meta-installer
// binary.
pub const TAG_ARG_APP_ID: &str = "appguid";
pub const APP_ARG_APP_NAME: &str = "appname";
pub const TAG_ARG_NEEDS_ADMIN: &str = "needsadmin";
pub const APP_ARG_INSTALL_DATA_INDEX: &str = "installdataindex";
pub const APP_ARG_UNTRUSTED_DATA: &str = "untrusteddata";

// This switch allows extra data to be communicated to the application
// installer. The extra data needs to be URL-encoded. The data will be decoded
// and written to the file, that is then passed in the command line to the
// application installer in the form "/installerdata=blah.dat". One per
// application.
pub const APP_ARG_INSTALLER_DATA: &str = "installerdata";
// LINT.ThenChange(tag_fuzztest.cc:TagArgs)
