// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/glib/gsettings.{h,cc}`.
//!
//! GSettings is a GLib (GIO) API, and no crate of this port has GLib. The
//! calls that the C++ makes are the traits below, which the caller supplies.
//! The memory object of the C++ is a `Rc`, and the `g_*_unref` calls are the
//! drops of those `Rc`s.
//!
//! The logging and the crash key of `ReportInvalidSchema` belong to the
//! embedder: it passes an [`InvalidSchemaReporter`] to
//! [`are_gdk_wayland_font_schemas_valid_with_reporter`].

use std::rc::Rc;

/// A key of a schema: `GSettingsSchemaKey`.
pub trait GSettingsSchemaKey {
    /// `g_settings_schema_key_get_value_type`, as a GVariant type string such
    /// as `"b"` for a boolean.
    fn value_type(&self) -> String;

    /// The first element of `g_settings_schema_key_get_range`, which is the
    /// range type (`"enum"`, `"range"`, ...). The outer `None` means that the key
    /// has no range, the inner `None` that the first element is missing.
    fn range_type(&self) -> Option<Option<String>>;
}

/// A schema: `GSettingsSchema`.
pub trait GSettingsSchema {
    /// `g_settings_schema_has_key`.
    fn has_key(&self, key: &str) -> bool;

    /// `g_settings_schema_get_key`. `None` if the key cannot be read.
    fn get_key(&self, key: &str) -> Option<Box<dyn GSettingsSchemaKey>>;
}

/// The default schema source: `g_settings_schema_source_get_default` and
/// `g_settings_schema_source_lookup`.
pub trait GSettingsSchemaSource {
    /// Returns true if there is a default schema source.
    fn has_default_source(&self) -> bool;

    /// Looks up `schema_id` in the default source, recursively. `None` if there
    /// is no default source or no such schema.
    fn lookup(&self, schema_id: &str) -> Option<Rc<dyn GSettingsSchema>>;
}

/// An object of GSettings (`GSettings*`).
pub trait GSettingsObject {
    /// The `settings-schema` property.
    fn settings_schema(&self) -> Option<Rc<dyn GSettingsSchema>>;
}

/// Creates GSettings objects: `g_settings_new_full(schema, nullptr, nullptr)`.
pub trait GSettingsFactory: GSettingsSchemaSource {
    /// Creates a settings object for `schema`.
    fn new_settings(&self, schema: Rc<dyn GSettingsSchema>) -> Rc<dyn GSettingsObject>;
}

/// `GSettingsNew`: the settings for `schema`, or `None` if the schema is not
/// installed. The schema is looked up first, because `g_settings_new` fails
/// fatally for a missing schema.
pub fn gsettings_new(
    factory: &dyn GSettingsFactory,
    schema: &str,
) -> Option<Rc<dyn GSettingsObject>> {
    let settings_schema = factory.lookup(schema)?;
    Some(factory.new_settings(settings_schema))
}

/// `GSettingsHasKey`: true if `settings` has `key_name`, and if `expected_type`
/// is given, the key has that value type. `None` for an argument is false.
pub fn gsettings_has_key(
    settings: Option<&dyn GSettingsObject>,
    key_name: Option<&str>,
    expected_type: Option<&str>,
) -> bool {
    let (Some(settings), Some(key_name)) = (settings, key_name) else {
        return false;
    };
    let Some(schema) = settings.settings_schema() else {
        return false;
    };
    if !schema.has_key(key_name) {
        return false;
    }
    let Some(expected_type) = expected_type else {
        return true;
    };
    match schema.get_key(key_name) {
        Some(key) => key.value_type() == expected_type,
        None => false,
    }
}

/// Receives what `ReportInvalidSchema` of the C++ reports: it logs the problem
/// and sets a crash key. The embedder supplies the logging and the crash key.
pub trait InvalidSchemaReporter {
    /// Reports that `key` of `schema` is invalid for `reason`, such as
    /// `"missing"`, `"get-key-failed"`, `"no-range"` or `"not-enum(range)"`.
    fn report_invalid_schema(&self, schema: &str, key: &str, reason: &str);
}

/// A reporter that drops every report.
pub struct NoInvalidSchemaReport;

impl InvalidSchemaReporter for NoInvalidSchemaReport {
    fn report_invalid_schema(&self, _schema: &str, _key: &str, _reason: &str) {}
}

/// `AreGdkWaylandFontSchemasValid`: the font schema that GDK reads, if there is
/// one, has the keys of the expected type. Without a schema, the result is true,
/// because GDK falls back to default values. Problems are dropped: use
/// [`are_gdk_wayland_font_schemas_valid_with_reporter`] to see them.
pub fn are_gdk_wayland_font_schemas_valid(source: &dyn GSettingsSchemaSource) -> bool {
    are_gdk_wayland_font_schemas_valid_with_reporter(source, &NoInvalidSchemaReport)
}

/// [`are_gdk_wayland_font_schemas_valid`], which passes each problem to
/// `reporter` before it returns false.
pub fn are_gdk_wayland_font_schemas_valid_with_reporter(
    source: &dyn GSettingsSchemaSource,
    reporter: &dyn InvalidSchemaReporter,
) -> bool {
    // These must be kept in sync with update_xft_settings() in GDK's
    // gdk/wayland/gdkscreen-wayland.c.
    const INTERFACES: [(&str, [&str; 3]); 2] = [
        (
            "org.gnome.desktop.interface",
            ["font-antialiasing", "font-hinting", "font-rgba-order"],
        ),
        (
            "org.gnome.settings-daemon.plugins.xsettings",
            ["antialiasing", "hinting", "rgba-order"],
        ),
    ];

    if !source.has_default_source() {
        return true;
    }
    for (interface, keys) in INTERFACES {
        let Some(schema) = source.lookup(interface) else {
            // Not an error, try the next schema.
            continue;
        };
        for key_string in keys {
            // Checking for the key first is required, otherwise get_key could fail.
            if !schema.has_key(key_string) {
                reporter.report_invalid_schema(interface, key_string, "missing");
                return false;
            }
            let Some(key) = schema.get_key(key_string) else {
                reporter.report_invalid_schema(interface, key_string, "get-key-failed");
                return false;
            };
            let Some(range) = key.range_type() else {
                reporter.report_invalid_schema(interface, key_string, "no-range");
                return false;
            };
            // The range is "enum" for the values of the key in GDK. A range
            // without a type string is reported as "null", as in the C++.
            match range.as_deref() {
                Some("enum") => {}
                Some(other) => {
                    let reason = format!("not-enum({other})");
                    reporter.report_invalid_schema(interface, key_string, &reason);
                    return false;
                }
                None => {
                    reporter.report_invalid_schema(interface, key_string, "not-enum(null)");
                    return false;
                }
            }
        }
        // Valid schema. Return now since GDK uses the first present schema.
        return true;
    }
    // No schema found. This is acceptable, because GDK will fall back to using
    // default values.
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A schema with the keys listed, each with a value type and a range type.
    struct FakeSchema {
        keys: HashMap<&'static str, (&'static str, Option<Option<&'static str>>)>,
    }

    struct FakeKey {
        value_type: &'static str,
        range_type: Option<Option<&'static str>>,
    }

    impl GSettingsSchemaKey for FakeKey {
        fn value_type(&self) -> String {
            self.value_type.to_string()
        }
        fn range_type(&self) -> Option<Option<String>> {
            self.range_type.map(|range| range.map(str::to_string))
        }
    }

    impl GSettingsSchema for FakeSchema {
        fn has_key(&self, key: &str) -> bool {
            self.keys.contains_key(key)
        }
        fn get_key(&self, key: &str) -> Option<Box<dyn GSettingsSchemaKey>> {
            let (value_type, range_type) = self.keys.get(key)?;
            Some(Box::new(FakeKey {
                value_type,
                range_type: *range_type,
            }))
        }
    }

    /// The "org.gnome.desktop.notifications" schema, with the two keys of the
    /// tests of the C++ (the real schema is not installed here).
    fn notifications_schema() -> Rc<dyn GSettingsSchema> {
        Rc::new(FakeSchema {
            keys: HashMap::from([
                ("show-banners", ("b", None)),
                ("application-children", ("as", None)),
            ]),
        })
    }

    struct FakeObject {
        schema: Option<Rc<dyn GSettingsSchema>>,
    }

    impl GSettingsObject for FakeObject {
        fn settings_schema(&self) -> Option<Rc<dyn GSettingsSchema>> {
            self.schema.clone()
        }
    }

    struct FakeFactory {
        schemas: HashMap<&'static str, Rc<dyn GSettingsSchema>>,
        has_source: bool,
        created: RefCell<Vec<String>>,
    }

    impl FakeFactory {
        fn with_notifications() -> Self {
            FakeFactory {
                schemas: HashMap::from([(
                    "org.gnome.desktop.notifications",
                    notifications_schema(),
                )]),
                has_source: true,
                created: RefCell::new(Vec::new()),
            }
        }
    }

    impl GSettingsSchemaSource for FakeFactory {
        fn has_default_source(&self) -> bool {
            self.has_source
        }
        fn lookup(&self, schema_id: &str) -> Option<Rc<dyn GSettingsSchema>> {
            if !self.has_source {
                return None;
            }
            self.schemas.get(schema_id).cloned()
        }
    }

    impl GSettingsFactory for FakeFactory {
        fn new_settings(&self, schema: Rc<dyn GSettingsSchema>) -> Rc<dyn GSettingsObject> {
            self.created.borrow_mut().push("created".to_string());
            Rc::new(FakeObject {
                schema: Some(schema),
            })
        }
    }

    fn settings(factory: &FakeFactory) -> Option<Rc<dyn GSettingsObject>> {
        gsettings_new(factory, "org.gnome.desktop.notifications")
    }

    #[test]
    fn has_key_handles_null_inputs() {
        let factory = FakeFactory::with_notifications();
        assert!(!gsettings_has_key(None, Some("show-banners"), Some("b")));
        assert!(!gsettings_has_key(None, Some("show-banners"), None));
        assert!(!gsettings_has_key(None, None, None));

        let settings = settings(&factory);
        let settings = settings.as_deref();
        assert!(!gsettings_has_key(settings, None, Some("b")));
        assert!(!gsettings_has_key(settings, None, None));
    }

    #[test]
    fn has_key_validates_presence_and_type() {
        let factory = FakeFactory::with_notifications();
        let settings = settings(&factory);
        let settings = settings.as_deref();

        // Boolean key matches boolean or wildcard expected type, not string.
        assert!(gsettings_has_key(settings, Some("show-banners"), Some("b")));
        assert!(gsettings_has_key(settings, Some("show-banners"), None));
        assert!(!gsettings_has_key(
            settings,
            Some("show-banners"),
            Some("s")
        ));

        // String-array key does not match boolean.
        assert!(gsettings_has_key(
            settings,
            Some("application-children"),
            Some("as")
        ));
        assert!(gsettings_has_key(
            settings,
            Some("application-children"),
            None
        ));
        assert!(!gsettings_has_key(
            settings,
            Some("application-children"),
            Some("b")
        ));

        // Missing key returns false regardless of expected type.
        assert!(!gsettings_has_key(
            settings,
            Some("nonexistent-key"),
            Some("b")
        ));
        assert!(!gsettings_has_key(settings, Some("nonexistent-key"), None));
    }

    #[test]
    fn new_needs_an_installed_schema() {
        let mut factory = FakeFactory::with_notifications();
        assert!(gsettings_new(&factory, "org.example.missing").is_none());
        assert!(factory.created.borrow().is_empty());
        factory.has_source = false;
        assert!(settings(&factory).is_none());
    }

    #[test]
    fn font_schemas_are_valid_without_a_source() {
        let mut factory = FakeFactory::with_notifications();
        factory.has_source = false;
        assert!(are_gdk_wayland_font_schemas_valid(&factory));
    }

    #[test]
    fn font_schemas_are_valid_without_a_schema() {
        let factory = FakeFactory {
            schemas: HashMap::new(),
            has_source: true,
            created: RefCell::new(Vec::new()),
        };
        assert!(are_gdk_wayland_font_schemas_valid(&factory));
    }

    fn font_schema(
        interface_keys: &[(&'static str, &'static str, Option<Option<&'static str>>)],
    ) -> Rc<dyn GSettingsSchema> {
        Rc::new(FakeSchema {
            keys: interface_keys
                .iter()
                .map(|(key, value_type, range)| (*key, (*value_type, *range)))
                .collect(),
        })
    }

    #[test]
    fn font_schemas_check_each_key() {
        let good = [
            ("font-antialiasing", "s", Some(Some("enum"))),
            ("font-hinting", "s", Some(Some("enum"))),
            ("font-rgba-order", "s", Some(Some("enum"))),
        ];
        let factory = FakeFactory {
            schemas: HashMap::from([("org.gnome.desktop.interface", font_schema(&good))]),
            has_source: true,
            created: RefCell::new(Vec::new()),
        };
        assert!(are_gdk_wayland_font_schemas_valid(&factory));

        for bad in [
            // A key that is missing.
            &good[..2],
            // A key that has no range.
            &[
                ("font-antialiasing", "s", Some(Some("enum"))),
                ("font-hinting", "s", None),
                ("font-rgba-order", "s", Some(Some("enum"))),
            ][..],
            // A range that is not an enum.
            &[
                ("font-antialiasing", "s", Some(Some("enum"))),
                ("font-hinting", "s", Some(Some("range"))),
                ("font-rgba-order", "s", Some(Some("enum"))),
            ][..],
            // A range without a type string.
            &[
                ("font-antialiasing", "s", Some(Some("enum"))),
                ("font-hinting", "s", Some(None)),
                ("font-rgba-order", "s", Some(Some("enum"))),
            ][..],
        ] {
            let factory = FakeFactory {
                schemas: HashMap::from([("org.gnome.desktop.interface", font_schema(bad))]),
                has_source: true,
                created: RefCell::new(Vec::new()),
            };
            assert!(!are_gdk_wayland_font_schemas_valid(&factory));
        }
    }

    /// Records each report, as the log and the crash key of the C++ would.
    #[derive(Default)]
    struct RecordingReporter {
        reports: RefCell<Vec<(String, String, String)>>,
    }

    impl InvalidSchemaReporter for RecordingReporter {
        fn report_invalid_schema(&self, schema: &str, key: &str, reason: &str) {
            self.reports.borrow_mut().push((
                schema.to_string(),
                key.to_string(),
                reason.to_string(),
            ));
        }
    }

    /// A schema that lists a key, but cannot give it (`g_settings_schema_get_key`
    /// returns null).
    struct UnreadableKeySchema;

    impl GSettingsSchema for UnreadableKeySchema {
        fn has_key(&self, _key: &str) -> bool {
            true
        }
        fn get_key(&self, _key: &str) -> Option<Box<dyn GSettingsSchemaKey>> {
            None
        }
    }

    /// Runs the check on the interface schema `schema` and returns the reports.
    fn reports_for(schema: Rc<dyn GSettingsSchema>) -> (bool, Vec<(String, String, String)>) {
        let factory = FakeFactory {
            schemas: HashMap::from([("org.gnome.desktop.interface", schema)]),
            has_source: true,
            created: RefCell::new(Vec::new()),
        };
        let reporter = RecordingReporter::default();
        let valid = are_gdk_wayland_font_schemas_valid_with_reporter(&factory, &reporter);
        (valid, reporter.reports.into_inner())
    }

    fn report(key: &str, reason: &str) -> (String, String, String) {
        (
            "org.gnome.desktop.interface".to_string(),
            key.to_string(),
            reason.to_string(),
        )
    }

    #[test]
    fn invalid_keys_are_reported_with_their_reason() {
        // A key that is missing.
        let (valid, reports) = reports_for(font_schema(&[
            ("font-antialiasing", "s", Some(Some("enum"))),
            ("font-hinting", "s", Some(Some("enum"))),
        ]));
        assert!(!valid);
        assert_eq!(reports, vec![report("font-rgba-order", "missing")]);

        // A key that cannot be read.
        let (valid, reports) = reports_for(Rc::new(UnreadableKeySchema));
        assert!(!valid);
        assert_eq!(reports, vec![report("font-antialiasing", "get-key-failed")]);

        // A key that has no range.
        let (valid, reports) = reports_for(font_schema(&[
            ("font-antialiasing", "s", Some(Some("enum"))),
            ("font-hinting", "s", None),
            ("font-rgba-order", "s", Some(Some("enum"))),
        ]));
        assert!(!valid);
        assert_eq!(reports, vec![report("font-hinting", "no-range")]);

        // A range that is not an enum, and a range without a type string.
        let (valid, reports) = reports_for(font_schema(&[
            ("font-antialiasing", "s", Some(Some("range"))),
            ("font-hinting", "s", Some(Some("enum"))),
            ("font-rgba-order", "s", Some(Some("enum"))),
        ]));
        assert!(!valid);
        assert_eq!(
            reports,
            vec![report("font-antialiasing", "not-enum(range)")]
        );

        let (valid, reports) = reports_for(font_schema(&[
            ("font-antialiasing", "s", Some(Some("enum"))),
            ("font-hinting", "s", Some(None)),
            ("font-rgba-order", "s", Some(Some("enum"))),
        ]));
        assert!(!valid);
        assert_eq!(reports, vec![report("font-hinting", "not-enum(null)")]);
    }

    #[test]
    fn valid_schema_reports_nothing() {
        let (valid, reports) = reports_for(font_schema(&[
            ("font-antialiasing", "s", Some(Some("enum"))),
            ("font-hinting", "s", Some(Some("enum"))),
            ("font-rgba-order", "s", Some(Some("enum"))),
        ]));
        assert!(valid);
        assert!(reports.is_empty());
    }

    #[test]
    fn font_schema_falls_back_to_the_second_interface() {
        let good = [
            ("antialiasing", "s", Some(Some("enum"))),
            ("hinting", "s", Some(Some("enum"))),
            ("rgba-order", "s", Some(Some("enum"))),
        ];
        let factory = FakeFactory {
            schemas: HashMap::from([(
                "org.gnome.settings-daemon.plugins.xsettings",
                font_schema(&good),
            )]),
            has_source: true,
            created: RefCell::new(Vec::new()),
        };
        assert!(are_gdk_wayland_font_schemas_valid(&factory));
    }
}
