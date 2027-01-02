// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/arc/intent.h` and `intent.cc`.

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeTicks;

/// `arc::kInitialStartParam`.
pub const INITIAL_START_PARAM: &str = "initialStart";
/// `arc::kRequestStartTimeParamKey`.
pub const REQUEST_START_TIME_PARAM_KEY: &str = "S.org.chromium.arc.request.start";
/// `arc::kRequestDeferredStartTimeParamKey`.
pub const REQUEST_DEFERRED_START_TIME_PARAM_KEY: &str = "S.org.chromium.arc.request.deferred.start";

/// `arc::kAction`.
pub const ACTION: &str = "action";
/// `arc::kCategory`.
pub const CATEGORY: &str = "category";
/// `arc::kComponent`.
pub const COMPONENT: &str = "component";
/// `arc::kEndSuffix`.
pub const END_SUFFIX: &str = "end";
/// `arc::kIntentPrefix`.
pub const INTENT_PREFIX: &str = "#Intent";
/// `arc::kLaunchFlags`.
pub const LAUNCH_FLAGS: &str = "launchFlags";
/// `arc::kCategoryLauncher`.
pub const CATEGORY_LAUNCHER: &str = "android.intent.category.LAUNCHER";

/// The action of the main entry of an app. Not exported by the C++ header.
const ACTION_MAIN: &str = "android.intent.action.MAIN";

/// `arc::Intent`: a parsed intent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Intent {
    action: String,
    category: String,
    package_name: String,
    activity: String,
    launch_flags: u32,
    extra_params: Vec<String>,
}

impl Intent {
    /// `Intent::FLAG_ACTIVITY_NEW_TASK`.
    pub const FLAG_ACTIVITY_NEW_TASK: u32 = 0x1000_0000;
    /// `Intent::FLAG_RECEIVER_NO_ABORT`.
    pub const FLAG_RECEIVER_NO_ABORT: u32 = 0x0800_0000;
    /// `Intent::FLAG_ACTIVITY_RESET_TASK_IF_NEEDED`.
    pub const FLAG_ACTIVITY_RESET_TASK_IF_NEEDED: u32 = 0x0020_0000;
    /// `Intent::FLAG_ACTIVITY_LAUNCH_ADJACENT`.
    pub const FLAG_ACTIVITY_LAUNCH_ADJACENT: u32 = 0x0000_1000;

    /// `Intent::Get`: parses `intent_as_string`. Returns `None` when it cannot
    /// be parsed. The C++ returns `nullptr`.
    pub fn get(intent_as_string: &str) -> Option<Intent> {
        let parts: Vec<&str> = intent_as_string
            .split(';')
            .map(trim_ascii_whitespace)
            .collect();
        if parts.len() < 2 || parts[0] != INTENT_PREFIX || parts[parts.len() - 1] != END_SUFFIX {
            return None;
        }

        let mut intent = Intent::default();
        for part in &parts[1..parts.len() - 1] {
            let Some(separator) = part.find('=') else {
                if part.is_empty() {
                    // An intent must not have an empty parameter (`;;`). The
                    // Android framework fails on it.
                    return None;
                }
                intent.add_extra_param(part);
                continue;
            };
            let key = &part[..separator];
            let value = &part[separator + 1..];
            if key == ACTION {
                intent.action = value.to_owned();
            } else if key == CATEGORY {
                intent.category = value.to_owned();
            } else if key == LAUNCH_FLAGS {
                intent.launch_flags = hex_string_to_uint(value)?;
            } else if key == COMPONENT {
                let component_separator = value.find('/')?;
                let package_name = &value[..component_separator];
                let activity_compact_name = &value[component_separator + 1..];
                intent.package_name = package_name.to_owned();
                if activity_compact_name.starts_with('.') {
                    intent.activity = format!("{package_name}{activity_compact_name}");
                } else {
                    intent.activity = activity_compact_name.to_owned();
                }
            } else {
                intent.add_extra_param(part);
            }
        }
        Some(intent)
    }

    /// The action, from the `action` label.
    pub fn action(&self) -> &str {
        &self.action
    }

    /// Sets the action.
    pub fn set_action(&mut self, action: &str) {
        self.action = action.to_owned();
    }

    /// The category, from the `category` label.
    pub fn category(&self) -> &str {
        &self.category
    }

    /// Sets the category.
    pub fn set_category(&mut self, category: &str) {
        self.category = category.to_owned();
    }

    /// The package name, from the part of `component` before the slash.
    pub fn package_name(&self) -> &str {
        &self.package_name
    }

    /// Sets the package name.
    pub fn set_package_name(&mut self, package_name: &str) {
        self.package_name = package_name.to_owned();
    }

    /// The activity, from the part of `component` after the slash.
    pub fn activity(&self) -> &str {
        &self.activity
    }

    /// Sets the activity.
    pub fn set_activity(&mut self, activity: &str) {
        self.activity = activity.to_owned();
    }

    /// The launch flags, from the `launchFlags` label.
    pub fn launch_flags(&self) -> u32 {
        self.launch_flags
    }

    /// Sets the launch flags.
    pub fn set_launch_flags(&mut self, launch_flags: u32) {
        self.launch_flags = launch_flags;
    }

    /// The other parameters, in order.
    pub fn extra_params(&self) -> &[String] {
        &self.extra_params
    }

    /// `Intent::AddExtraParam`.
    pub fn add_extra_param(&mut self, extra_param: &str) {
        self.extra_params.push(extra_param.to_owned());
    }

    /// `Intent::HasExtraParam`.
    pub fn has_extra_param(&self, extra_param: &str) -> bool {
        self.extra_params.iter().any(|param| param == extra_param)
    }

    /// `Intent::GetExtraParamValue`: finds the first extra parameter that
    /// starts with `extra_param_key=`, and returns the text after the `=`.
    pub fn get_extra_param_value(&self, extra_param_key: &str) -> Option<String> {
        let find_key = format!("{extra_param_key}=");
        self.extra_params
            .iter()
            .find_map(|param| param.strip_prefix(find_key.as_str()))
            .map(str::to_owned)
    }
}

/// `base::HexStringToUInt`. A leading `+` is accepted, and after it an optional
/// `0x` prefix when at least one digit follows it. Fails on an empty text, a
/// non-hex character and a value that does not fit in 32 bits.
fn hex_string_to_uint(text: &str) -> Option<u32> {
    // `StringToNumber` skips one `+` before the digits.
    let text = text.strip_prefix('+').unwrap_or(text);
    let digits = match text.get(..2) {
        Some("0x") | Some("0X") if text.len() > 2 => &text[2..],
        _ => text,
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: u32 = 0;
    for c in digits.chars() {
        let digit = c.to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(digit)?;
    }
    Some(value)
}

/// `arc::GetLaunchIntent`: an intent that launches the activity of
/// `package_name`. `extra_params` are added to it.
pub fn get_launch_intent(package_name: &str, activity: &str, extra_params: &[String]) -> String {
    let extra_params_extracted = if extra_params.is_empty() {
        String::new()
    } else {
        format!("{};", extra_params.join(";"))
    };

    // Remove the package name prefix, if the activity starts with it.
    let activity_compact_name = activity.strip_prefix(package_name).unwrap_or(activity);

    // The format is
    // #Intent;action=android.intent.action.MAIN;
    //         category=android.intent.category.LAUNCHER;
    //         launchFlags=0x10210000;
    //         component=package_name/activity;
    //         param1;param2;end
    format!(
        "{INTENT_PREFIX};{ACTION}={ACTION_MAIN};{CATEGORY}={CATEGORY_LAUNCHER};{LAUNCH_FLAGS}=0x{:x};{COMPONENT}={package_name}/{activity_compact_name};{extra_params_extracted}{END_SUFFIX}",
        Intent::FLAG_ACTIVITY_NEW_TASK | Intent::FLAG_ACTIVITY_RESET_TASK_IF_NEEDED,
    )
}

/// `arc::AppendLaunchIntent`: adds `extra_params` before the `end` of
/// `launch_intent`. A text that is not an intent ending in `end` is returned
/// as it is.
pub fn append_launch_intent(launch_intent: &str, extra_params: &[String]) -> String {
    let Some(semicolon) = launch_intent.rfind(';') else {
        return launch_intent.to_owned();
    };
    let insert_point = semicolon + 1;
    let end = &launch_intent[insert_point..];
    if end != END_SUFFIX {
        return launch_intent.to_owned();
    }
    let extra_params_extracted = format!("{};", extra_params.join(";"));
    format!(
        "{}{extra_params_extracted}{end}",
        &launch_intent[..insert_point]
    )
}

/// `arc::CreateIntentTicksExtraParam`: a `key=value` pair, where the value is
/// `ticks` in milliseconds since the origin of `TimeTicks`.
pub fn create_intent_ticks_extra_param(param_key: &str, ticks: TimeTicks) -> String {
    format!("{param_key}={}", ticks.since_origin().in_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arc_app_shelf_id::ArcAppShelfId;
    use chromium_base::time::TimeDelta;

    // `kPlayStorePackage`, `kPlayStoreActivity` and `kPlayStoreAppId` of
    // `chromeos/ash/experiences/arc/app/arc_app_constants.h`.
    const PLAY_STORE_PACKAGE: &str = "com.android.vending";
    const PLAY_STORE_ACTIVITY: &str = "com.android.vending.AssetBrowserActivity";

    fn play_store_initial_launch_intent() -> String {
        get_launch_intent(
            PLAY_STORE_PACKAGE,
            PLAY_STORE_ACTIVITY,
            &[INITIAL_START_PARAM.to_owned()],
        )
    }

    #[test]
    fn launch_intent() {
        let launch_intent = play_store_initial_launch_intent();
        let intent1 = Intent::get(&launch_intent).expect("intent");
        assert_eq!(intent1.action(), "android.intent.action.MAIN");
        assert_eq!(intent1.category(), "android.intent.category.LAUNCHER");
        assert_eq!(intent1.package_name(), PLAY_STORE_PACKAGE);
        assert_eq!(intent1.activity(), PLAY_STORE_ACTIVITY);
        assert_eq!(
            intent1.launch_flags(),
            Intent::FLAG_ACTIVITY_NEW_TASK | Intent::FLAG_ACTIVITY_RESET_TASK_IF_NEEDED
        );
        assert_eq!(intent1.extra_params().len(), 1);
        assert!(intent1.has_extra_param(INITIAL_START_PARAM));
    }

    #[test]
    fn launch_flags_with_other_bits() {
        let intent2 = Intent::get(
            "#Intent;launchFlags=0x18001000;\
             component=com.test.app/com.test.app.some.activity;\
             S.org.chromium.arc.shelf_group_id=some_shelf_group;end",
        )
        .expect("intent");
        assert_eq!(intent2.action(), "");
        assert_eq!(intent2.category(), "");
        assert_eq!(intent2.package_name(), "com.test.app");
        assert_eq!(intent2.activity(), "com.test.app.some.activity");
        assert_eq!(
            intent2.launch_flags(),
            Intent::FLAG_ACTIVITY_NEW_TASK
                | Intent::FLAG_RECEIVER_NO_ABORT
                | Intent::FLAG_ACTIVITY_LAUNCH_ADJACENT
        );
        assert_eq!(intent2.extra_params().len(), 1);
        assert!(intent2.has_extra_param("S.org.chromium.arc.shelf_group_id=some_shelf_group"));
    }

    #[test]
    fn append_launch_intent_adds_the_params() {
        let param1 = create_intent_ticks_extra_param(
            REQUEST_DEFERRED_START_TIME_PARAM_KEY,
            TimeTicks::from_origin(TimeDelta::from_millis(100)),
        );
        let param2 = create_intent_ticks_extra_param(
            REQUEST_START_TIME_PARAM_KEY,
            TimeTicks::from_origin(TimeDelta::from_millis(200)),
        );
        let launch_intent =
            append_launch_intent(&play_store_initial_launch_intent(), &[param1, param2]);

        let intent = Intent::get(&launch_intent).expect("intent");
        assert_eq!(intent.action(), "android.intent.action.MAIN");
        assert_eq!(intent.category(), "android.intent.category.LAUNCHER");
        assert_eq!(intent.package_name(), PLAY_STORE_PACKAGE);
        assert_eq!(intent.activity(), PLAY_STORE_ACTIVITY);
        assert_eq!(
            intent.launch_flags(),
            Intent::FLAG_ACTIVITY_NEW_TASK | Intent::FLAG_ACTIVITY_RESET_TASK_IF_NEEDED
        );
        assert_eq!(intent.extra_params().len(), 3);
        assert!(intent.has_extra_param(INITIAL_START_PARAM));
        assert_eq!(
            Some("100".to_owned()),
            intent.get_extra_param_value(REQUEST_DEFERRED_START_TIME_PARAM_KEY)
        );
        assert_eq!(
            Some("200".to_owned()),
            intent.get_extra_param_value(REQUEST_START_TIME_PARAM_KEY)
        );
    }

    #[test]
    fn create_intent_ticks_extra_param_formats_milliseconds() {
        assert_eq!(
            "S.org.chromium.arc.request.deferred.start=12345",
            create_intent_ticks_extra_param(
                "S.org.chromium.arc.request.deferred.start",
                TimeTicks::from_origin(TimeDelta::from_millis(12345)),
            )
        );
    }

    #[test]
    fn empty_extra_params() {
        let intent = Intent::get(&get_launch_intent(
            PLAY_STORE_PACKAGE,
            PLAY_STORE_ACTIVITY,
            &[],
        ))
        .expect("intent");
        assert!(intent.extra_params().is_empty());
    }

    #[test]
    fn shelf_group_id() {
        // `kPlayStoreAppId` of `chromeos/ash/experiences/arc/app/arc_app_constants.h`.
        const PLAY_STORE_APP_ID: &str = "cnbgggchhmkkdmeppjobngjoejnihlei";
        // Stands in for `ArcAppListPrefs::GetAppId(kTestPackage, kTestActivity)`,
        // which hashes the package and the activity and is not ported. The test
        // checks that the shelf id keeps the app id that it is given.
        const SHELF_APP_ID: &str = "abcdefghijklmnopabcdefghijklmnop";

        let shelf_id1 = ArcAppShelfId::from_intent_and_app_id(
            "#Intent;launchFlags=0x18001000;\
             component=com.test.app/com.test.app.some.activity;\
             S.org.chromium.arc.shelf_group_id=some_shelf_group;end",
            SHELF_APP_ID,
        );
        assert!(shelf_id1.has_shelf_group_id());
        assert_eq!("some_shelf_group", shelf_id1.shelf_group_id());
        assert_eq!(SHELF_APP_ID, shelf_id1.app_id());

        let shelf_id2 = ArcAppShelfId::from_intent_and_app_id(
            &play_store_initial_launch_intent(),
            PLAY_STORE_APP_ID,
        );
        assert!(!shelf_id2.has_shelf_group_id());
        assert_eq!(PLAY_STORE_APP_ID, shelf_id2.app_id());
    }

    #[test]
    fn launch_flags_accept_a_plus_sign() {
        assert_eq!(Some(0x10), hex_string_to_uint("+10"));
        assert_eq!(Some(0x10), hex_string_to_uint("+0x10"));
        assert_eq!(Some(0x10), hex_string_to_uint("0X10"));
        assert_eq!(None, hex_string_to_uint("+"));
        assert_eq!(None, hex_string_to_uint("++10"));
        assert_eq!(None, hex_string_to_uint("-10"));
        assert_eq!(None, hex_string_to_uint(" 10"));
        assert_eq!(None, hex_string_to_uint("0x"));
        assert_eq!(None, hex_string_to_uint("100000000"));
        assert_eq!(Some(u32::MAX), hex_string_to_uint("FFFFFFFF"));
    }

    #[test]
    fn wrong_intents() {
        // `;;` is a bad part here.
        assert_eq!(
            None,
            Intent::get(
                "#Intent;action=android.intent.action.MAIN;category=android.intent.category.LAUNCHER;launchFlags=0x10200000;component=com.android.vending/.AssetBrowserActivity;;end"
            )
        );
        assert!(Intent::get(
            "#Intent;action=android.intent.action.MAIN;category=android.intent.category.LAUNCHER;launchFlags=0x10200000;component=com.android.vending/.AssetBrowserActivity;end"
        )
        .is_some());
    }
}
