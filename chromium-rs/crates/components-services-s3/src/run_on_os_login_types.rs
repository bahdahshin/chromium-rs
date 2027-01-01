// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/run_on_os_login_types.h`
//! and `run_on_os_login_types.cc`.

use chromium_base::value::Dict;
use chromium_base::value::Value;
use components_services_s2::app_enum_to_string;

const LOGIN_MODE_KEY: &str = "login_mode";
const IS_MANAGED_KEY: &str = "is_managed";

/// `RunOnOsLoginMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunOnOsLoginMode {
    /// Used by app_update.cc: the mode is not known.
    Unknown = 0,
    /// The app does not run on OS login.
    NotRun = 1,
    /// The app runs in windowed mode on OS login.
    Windowed = 2,
}

impl RunOnOsLoginMode {
    /// `RunOnOsLoginMode::kMaxValue`.
    pub const MAX_VALUE: RunOnOsLoginMode = RunOnOsLoginMode::Windowed;
}

app_enum_to_string!(RunOnOsLoginMode, Unknown, NotRun, Windowed);

/// The run-on-OS-login setting of an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOnOsLogin {
    /// The mode. Whether it is set by policy is in `is_managed`.
    pub login_mode: RunOnOsLoginMode,
    /// Whether the mode is controlled by a policy.
    pub is_managed: bool,
}

/// `RunOnOsLoginPtr`.
pub type RunOnOsLoginPtr = Box<RunOnOsLogin>;

impl RunOnOsLogin {
    /// `RunOnOsLogin(RunOnOsLoginMode login_mode, bool is_managed)`.
    pub fn new(login_mode: RunOnOsLoginMode, is_managed: bool) -> Self {
        Self {
            login_mode,
            is_managed,
        }
    }
}

impl Default for RunOnOsLogin {
    /// `RunOnOsLogin()`. The C++ leaves both fields unset; here the mode is
    /// `Unknown` and `is_managed` is false.
    fn default() -> Self {
        Self::new(RunOnOsLoginMode::Unknown, false)
    }
}

/// `ConvertRunOnOsLoginToDict`: a dictionary with `login_mode` (an int)
/// and `is_managed` (a bool).
pub fn convert_run_on_os_login_to_dict(run_on_os_login: &RunOnOsLogin) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        LOGIN_MODE_KEY.to_owned(),
        Value::Int(run_on_os_login.login_mode as i32),
    );
    dict.insert(
        IS_MANAGED_KEY.to_owned(),
        Value::Bool(run_on_os_login.is_managed),
    );
    dict
}

/// `ConvertDictToRunOnOsLogin`. Returns `None` for a missing dictionary, an
/// unknown mode, or a missing `is_managed`.
pub fn convert_dict_to_run_on_os_login(dict: Option<&Dict>) -> Option<RunOnOsLogin> {
    let dict = dict?;
    let login_mode = match dict.get(LOGIN_MODE_KEY) {
        Some(Value::Int(mode)) => *mode,
        _ => return None,
    };
    if login_mode < RunOnOsLoginMode::Unknown as i32
        || login_mode > RunOnOsLoginMode::MAX_VALUE as i32
    {
        return None;
    }
    let is_managed = match dict.get(IS_MANAGED_KEY) {
        Some(Value::Bool(is_managed)) => *is_managed,
        _ => return None,
    };
    let login_mode = match login_mode {
        0 => RunOnOsLoginMode::Unknown,
        1 => RunOnOsLoginMode::NotRun,
        _ => RunOnOsLoginMode::Windowed,
    };
    Some(RunOnOsLogin::new(login_mode, is_managed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_run_on_os_login_convert() {
        // A missing dictionary does not convert.
        assert!(convert_dict_to_run_on_os_login(None).is_none());

        let run_on_os_login = RunOnOsLogin::new(RunOnOsLoginMode::NotRun, true);
        let dict = convert_run_on_os_login_to_dict(&run_on_os_login);
        assert_eq!(
            convert_dict_to_run_on_os_login(Some(&dict)),
            Some(run_on_os_login)
        );

        let run_on_os_login = RunOnOsLogin::new(RunOnOsLoginMode::Windowed, false);
        let dict = convert_run_on_os_login_to_dict(&run_on_os_login);
        assert_eq!(
            convert_dict_to_run_on_os_login(Some(&dict)),
            Some(run_on_os_login)
        );
    }

    #[test]
    fn rejects_out_of_range_mode_and_bad_types() {
        let mut dict = Dict::new();
        dict.insert(LOGIN_MODE_KEY.to_owned(), Value::Int(3));
        dict.insert(IS_MANAGED_KEY.to_owned(), Value::Bool(false));
        assert!(convert_dict_to_run_on_os_login(Some(&dict)).is_none());

        dict.insert(LOGIN_MODE_KEY.to_owned(), Value::Double(1.0));
        assert!(convert_dict_to_run_on_os_login(Some(&dict)).is_none());

        dict.insert(LOGIN_MODE_KEY.to_owned(), Value::Int(1));
        dict.remove(IS_MANAGED_KEY);
        assert!(convert_dict_to_run_on_os_login(Some(&dict)).is_none());
    }
}
