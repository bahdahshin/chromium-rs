// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/mapping/metrics_name_mapper.{h,cc}`.
//!
//! The C++ keeps the embedder's defaults in a process-wide static, guarded by
//! atomics. Here they are per thread, so that tests on several threads do not
//! see each other's defaults. The names that `SetDefaults()` stores are leaked
//! once into `&'static str`, which is what the C++ static storage gives them.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Weak;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_decode;
use chromium_proto::components::metrics::mapping::metrics_name_mapping::MetricsNameMappingConfiguration;
use chromium_proto::wire::Message;
use components_metrics_s4::mapping::metrics_mapping_features::{
    WEBIUM_METRICS_MAPPING, WEBIUM_METRICS_MAPPING_CONFIG,
};

/// `base::HistogramBase::kExemptFromNameMappingFlag`.
pub const EXEMPT_FROM_NAME_MAPPING_FLAG: i32 = 0x100;

/// A built-in rule with the meaning of a served `MetricsNameMapping`: keeps
/// `metric_name`, or renames it to `new_metric_name` if that is not empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule<'a> {
    pub metric_name: &'a str,
    pub new_metric_name: &'a str,
}

/// The defaults registered by [`MetricsNameMapper::set_defaults`].
#[derive(Default)]
struct Defaults {
    registered: bool,
    /// Set once any mapper is constructed.
    locked: bool,
    /// Built-in rules, in the same form as [`MetricsNameMapper::exact_rules`].
    rules: BTreeMap<String, Option<&'static str>>,
    allowed_prefixes: Vec<&'static str>,
}

thread_local! {
    static DEFAULTS: RefCell<Defaults> = RefCell::new(Defaults::default());
}

/// `GetDefaults()`: runs `f` on the registered defaults of this thread.
fn get_defaults<R>(f: impl FnOnce(&RefCell<Defaults>) -> R) -> R {
    DEFAULTS.with(f)
}

fn parse_config(base64_config: Option<&str>) -> BTreeMap<String, Option<String>> {
    let Some(base64_config) = base64_config.filter(|c| !c.is_empty()) else {
        return BTreeMap::new();
    };
    let Some(serialized_proto) = base64_decode(base64_config) else {
        return BTreeMap::new();
    };
    let Ok(config) = MetricsNameMappingConfiguration::decode(&serialized_proto) else {
        return BTreeMap::new();
    };
    let mut exact_rules = BTreeMap::new();
    for rule in &config.rules {
        let Some(metric_name) = rule.metric_name.as_deref().filter(|n| !n.is_empty()) else {
            // Wildcards are not supported, so skip any rule without a metric name.
            continue;
        };
        // Accepts only the non-empty new metric name.
        let new_name = rule
            .new_metric_name
            .as_deref()
            .filter(|n| !n.is_empty())
            .map(str::to_owned);
        // The first rule for a metric name wins, as with `try_emplace`.
        exact_rules
            .entry(metric_name.to_owned())
            .or_insert(new_name);
    }
    exact_rules
}

/// Evaluates whether a given metric should be allowed, dropped, or renamed based
/// on embedder-supplied defaults and an optional server-provided configuration.
pub struct MetricsNameMapper {
    /// Maps a metric name to an optional new name. `None` means the metric is
    /// allowed with its original name.
    exact_rules: BTreeMap<String, Option<String>>,
}

impl MetricsNameMapper {
    /// Registers the embedder's built-in `rules` and the `allowed_prefixes` of
    /// metric names that are kept when no rule matches. Copies its arguments
    /// into storage that lives until the thread ends. Call at most once, during
    /// startup before any mapper is constructed.
    ///
    /// Like served rules, these apply only to histograms that a mapper
    /// evaluates.
    ///
    /// # Panics
    ///
    /// Panics if the defaults were already registered, if a mapper has been
    /// constructed since the last reset, if a metric name is empty, or if a
    /// prefix is empty (an empty prefix would keep every metric).
    pub fn set_defaults(rules: &[Rule<'_>], allowed_prefixes: &[&str]) {
        get_defaults(|defaults| {
            let mut defaults = defaults.borrow_mut();
            // Defaults must be registered once before any mapper is
            // constructed.
            assert!(!defaults.registered, "SetDefaults() called twice");
            assert!(!defaults.locked, "SetDefaults() called after a mapper");
            defaults.registered = true;
            for rule in rules {
                assert!(!rule.metric_name.is_empty(), "empty metric name");
                let new_name: Option<&'static str> = if rule.new_metric_name.is_empty() {
                    None
                } else {
                    Some(Box::leak(rule.new_metric_name.to_owned().into_boxed_str()))
                };
                // Like server rules, the first rule for a metric name wins.
                defaults
                    .rules
                    .entry(rule.metric_name.to_owned())
                    .or_insert(new_name);
            }
            for prefix in allowed_prefixes {
                assert!(!prefix.is_empty(), "empty prefix");
                defaults
                    .allowed_prefixes
                    .push(Box::leak((*prefix).to_owned().into_boxed_str()));
            }
        });
    }

    /// Clears the defaults so that a test can register its own. Names returned
    /// for built-in rules before this call stay valid, since they are leaked.
    pub fn reset_defaults_for_testing() {
        get_defaults(|defaults| *defaults.borrow_mut() = Defaults::default());
    }

    /// Creates a mapper from a base64-encoded proto. A missing, empty, or
    /// malformed configuration gives a mapper with no server rules.
    pub fn new(base64_config: Option<&str>) -> Self {
        let exact_rules = parse_config(base64_config);
        get_defaults(|defaults| defaults.borrow_mut().locked = true);
        Self { exact_rules }
    }

    /// `MetricsNameMapper::CreateInstance()`: a mapper if the
    /// `WebiumMetricsMapping` feature is enabled in `features`, else `None`.
    pub fn create_instance(features: &FeatureList) -> Option<Box<Self>> {
        if features.is_enabled(&WEBIUM_METRICS_MAPPING) {
            let config = WEBIUM_METRICS_MAPPING_CONFIG.get_string(features);
            return Some(Box::new(Self::new(Some(&config))));
        }
        None
    }

    /// `GetWeakPtr()`. The mapper must be held in an `Rc` for this to hand out
    /// a `Weak`.
    pub fn get_weak_ptr(self: &std::rc::Rc<Self>) -> Weak<Self> {
        std::rc::Rc::downgrade(self)
    }

    /// Evaluates `metric_name` against the registered defaults and server rules,
    /// using the first match:
    /// 1. A built-in rule from [`MetricsNameMapper::set_defaults`]. Built-in
    ///    rules come first so that no server rule can undo a built-in rename.
    /// 2. A server-provided rule.
    /// 3. An allowed prefix from [`MetricsNameMapper::set_defaults`], which
    ///    keeps `metric_name`.
    /// 4. [`EXEMPT_FROM_NAME_MAPPING_FLAG`] in `flags`, which keeps
    ///    `metric_name`.
    ///
    /// A matching rule returns its new name, or `metric_name` if it has none.
    /// If nothing matches, returns an empty string to drop the metric.
    pub fn get_metrics_name_if_allowed<'a>(
        &self,
        metric_name: &'a str,
        flags: i32,
    ) -> Cow<'a, str> {
        let built_in = get_defaults(|defaults| defaults.borrow().rules.get(metric_name).copied());
        let exact_rule: Option<Option<Cow<'a, str>>> = match built_in {
            Some(new_name) => Some(new_name.map(Cow::Borrowed)),
            None => self
                .exact_rules
                .get(metric_name)
                .map(|new_name| new_name.as_ref().map(|n| Cow::Owned(n.clone()))),
        };
        if let Some(rule) = exact_rule {
            // A rule without an override name returns the original name.
            return rule.unwrap_or(Cow::Borrowed(metric_name));
        }
        let prefix_match = get_defaults(|defaults| {
            defaults
                .borrow()
                .allowed_prefixes
                .iter()
                .any(|prefix| metric_name.starts_with(prefix))
        });
        if prefix_match {
            return Cow::Borrowed(metric_name);
        }
        // Exempt histograms keep their names when no rule or allowed prefix
        // matches.
        if flags & EXEMPT_FROM_NAME_MAPPING_FLAG != 0 {
            return Cow::Borrowed(metric_name);
        }
        // Nothing matches, so the metric is dropped.
        Cow::Borrowed("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::strings::base64_encode;
    use chromium_proto::components::metrics::mapping::metrics_name_mapping::MetricsNameMapping;

    const NO_FLAGS: i32 = 0;

    fn rule(metric: &str, new_name: Option<&str>) -> MetricsNameMapping {
        MetricsNameMapping {
            metric_name: Some(metric.to_owned()),
            new_metric_name: new_name.map(str::to_owned),
            unknown_fields: Vec::new(),
        }
    }

    fn config_with(rules: Vec<MetricsNameMapping>) -> String {
        let config = MetricsNameMappingConfiguration {
            rules,
            unknown_fields: Vec::new(),
        };
        base64_encode(&config.encode())
    }

    /// Builds a mapper from `rules` without touching the defaults, which the
    /// caller has already set up or left empty.
    fn mapper_with_config(rules: Vec<MetricsNameMapping>) -> MetricsNameMapper {
        MetricsNameMapper::new(Some(&config_with(rules)))
    }

    const DEFAULT_RULES: [Rule<'static>; 2] = [
        Rule {
            metric_name: "Renamed.Metric",
            new_metric_name: "WebUI.TopChrome.Renamed.Metric",
        },
        Rule {
            metric_name: "Kept.Default",
            new_metric_name: "",
        },
    ];
    const DEFAULT_ALLOWED_PREFIXES: [&str; 1] = ["WebUI."];

    #[test]
    fn default_drop() {
        let mapper = mapper_with_config(Vec::new());
        assert_eq!(
            mapper.get_metrics_name_if_allowed("AnyHistogram", NO_FLAGS),
            ""
        );
    }

    #[test]
    fn exact_match_allow_with_rename() {
        let mapper = mapper_with_config(vec![rule("TargetHistogram", Some("RenamedHistogram"))]);
        assert_eq!(
            mapper.get_metrics_name_if_allowed("TargetHistogram", NO_FLAGS),
            "RenamedHistogram"
        );
        assert_eq!(
            mapper.get_metrics_name_if_allowed("OtherHistogram", NO_FLAGS),
            ""
        );
    }

    #[test]
    fn exact_match_allow_with_empty_rename_ignored() {
        let mapper = mapper_with_config(vec![rule("TargetHistogram", Some(""))]);
        assert_eq!(
            mapper.get_metrics_name_if_allowed("TargetHistogram", NO_FLAGS),
            "TargetHistogram"
        );
    }

    #[test]
    fn exact_match_allow_without_rename() {
        let mapper = mapper_with_config(vec![rule("TargetHistogram", None)]);
        assert_eq!(
            mapper.get_metrics_name_if_allowed("TargetHistogram", NO_FLAGS),
            "TargetHistogram"
        );
    }

    #[test]
    fn exact_match_first_rule_wins() {
        let mapper = mapper_with_config(vec![
            rule("TargetHistogram", Some("FirstRename")),
            rule("TargetHistogram", Some("SecondRename")),
        ]);
        assert_eq!(
            mapper.get_metrics_name_if_allowed("TargetHistogram", NO_FLAGS),
            "FirstRename"
        );
    }

    #[test]
    fn invalid_base64_config() {
        MetricsNameMapper::reset_defaults_for_testing();
        let mapper = MetricsNameMapper::new(Some("invalid_base64_%$#"));
        assert_eq!(
            mapper.get_metrics_name_if_allowed("AnyHistogram", NO_FLAGS),
            ""
        );
    }

    #[test]
    fn invalid_proto_config() {
        MetricsNameMapper::reset_defaults_for_testing();
        let mapper = MetricsNameMapper::new(Some(&base64_encode(b"invalid_proto_data")));
        assert_eq!(
            mapper.get_metrics_name_if_allowed("AnyHistogram", NO_FLAGS),
            ""
        );
    }

    fn mapper_with_defaults_and_served_rules() -> MetricsNameMapper {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
        mapper_with_config(vec![
            rule("Renamed.Metric", Some("Server.ShouldLose")),
            rule("Kept.Default", Some("Server.ShouldAlsoLose")),
            rule("Served.Metric", Some("Server.Renamed")),
            rule("Kept.Metric", None),
            rule("WebUI.Served", Some("Server.WebUI")),
        ])
    }

    #[test]
    fn evaluates_in_precedence_order() {
        let exempt = EXEMPT_FROM_NAME_MAPPING_FLAG;
        let cases: [(&str, &str, i32); 11] = [
            ("Renamed.Metric", "WebUI.TopChrome.Renamed.Metric", NO_FLAGS),
            ("Kept.Default", "Kept.Default", NO_FLAGS),
            ("Served.Metric", "Server.Renamed", NO_FLAGS),
            ("Kept.Metric", "Kept.Metric", NO_FLAGS),
            ("WebUI.Served", "Server.WebUI", NO_FLAGS),
            ("WebUI.Other", "WebUI.Other", NO_FLAGS),
            ("WebUIOther", "", NO_FLAGS),
            ("Renamed.Metric", "WebUI.TopChrome.Renamed.Metric", exempt),
            ("Served.Metric", "Server.Renamed", exempt),
            ("Unlisted.Metric", "Unlisted.Metric", exempt),
            ("Unlisted.Metric", "", NO_FLAGS),
        ];
        let mapper = mapper_with_defaults_and_served_rules();
        for (input, expected, flags) in cases {
            assert_eq!(
                mapper.get_metrics_name_if_allowed(input, flags),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn defaults_apply_with_empty_or_invalid_config() {
        for config in ["", "invalid_base64_%$#"] {
            MetricsNameMapper::reset_defaults_for_testing();
            MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
            let mapper = MetricsNameMapper::new(Some(config));
            assert_eq!(
                mapper.get_metrics_name_if_allowed("Renamed.Metric", NO_FLAGS),
                "WebUI.TopChrome.Renamed.Metric"
            );
            assert_eq!(
                mapper.get_metrics_name_if_allowed("WebUI.Other", NO_FLAGS),
                "WebUI.Other"
            );
            assert_eq!(
                mapper.get_metrics_name_if_allowed("Unlisted.Metric", NO_FLAGS),
                ""
            );
        }
    }

    #[test]
    fn create_instance_applies_defaults_only_when_enabled() {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
        let mut features = FeatureList::default();
        features.set_enabled(&WEBIUM_METRICS_MAPPING, false);
        assert!(MetricsNameMapper::create_instance(&features).is_none());

        let mut features = FeatureList::default();
        features.set_enabled(&WEBIUM_METRICS_MAPPING, true);
        let instance = MetricsNameMapper::create_instance(&features).expect("enabled");
        assert_eq!(
            instance.get_metrics_name_if_allowed("Renamed.Metric", NO_FLAGS),
            "WebUI.TopChrome.Renamed.Metric"
        );
        assert_eq!(
            instance.get_metrics_name_if_allowed("WebUI.Other", NO_FLAGS),
            "WebUI.Other"
        );
        assert_eq!(
            instance.get_metrics_name_if_allowed("Unlisted.Metric", NO_FLAGS),
            ""
        );
    }

    #[test]
    #[should_panic]
    fn set_defaults_rejects_empty_metric_name() {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(
            &[Rule {
                metric_name: "",
                new_metric_name: "New.Name",
            }],
            &[],
        );
    }

    #[test]
    #[should_panic]
    fn set_defaults_rejects_empty_prefix() {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(&[], &[""]);
    }

    #[test]
    #[should_panic]
    fn set_defaults_runs_only_once() {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
    }

    #[test]
    #[should_panic]
    fn set_defaults_after_mapper_construction_panics() {
        MetricsNameMapper::reset_defaults_for_testing();
        let _mapper = MetricsNameMapper::new(Some(""));
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
    }

    #[test]
    fn default_rename_outlives_mapper() {
        MetricsNameMapper::reset_defaults_for_testing();
        MetricsNameMapper::set_defaults(&DEFAULT_RULES, &DEFAULT_ALLOWED_PREFIXES);
        let mapper = MetricsNameMapper::new(Some(""));
        let renamed = mapper.get_metrics_name_if_allowed("Renamed.Metric", NO_FLAGS);
        drop(mapper);
        assert_eq!(renamed, "WebUI.TopChrome.Renamed.Metric");
    }
}
