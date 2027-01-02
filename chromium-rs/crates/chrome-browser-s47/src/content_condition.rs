// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/declarative_content/content_condition.h`
//! and `.cc`.

use std::collections::BTreeMap;

use chrome_browser_s15::content_predicate::ContentPredicateFactory;
use chromium_base::value::Value;
use extensions_common_s3::declarative_constants::{INSTANCE_TYPE, PAGE_STATE_MATCHER_TYPE};

/// Error messages. `kExpectedDictionary`.
const EXPECTED_DICTIONARY: &str = "A condition has to be a dictionary.";
/// `kConditionWithoutInstanceType`.
const CONDITION_WITHOUT_INSTANCE_TYPE: &str = "A condition had no instanceType";
/// `kExpectedOtherConditionType`.
const EXPECTED_OTHER_CONDITION_TYPE: &str =
    "Expected a condition of type declarativeContent.PageStateMatcher";
/// `kUnknownConditionAttribute`, with the `%s` of `StringPrintf` filled in.
fn unknown_condition_attribute(predicate_name: &str) -> String {
    format!("Unknown condition attribute '{predicate_name}'")
}

/// Representation of a condition in the Declarative Content API. A condition
/// consists of a set of predicates on the page state, all of which must be
/// satisfied for the condition to be fulfilled. `extensions::ContentCondition`.
///
/// A predicate is `None` where a factory returned a null predicate without an
/// error, which the C++ keeps as a null `unique_ptr` in the list.
pub struct ContentCondition<P: ?Sized> {
    /// The predicates, in the order in which the condition's keys are sorted.
    pub predicates: Vec<Option<Box<P>>>,
}

impl<P: ?Sized> ContentCondition<P> {
    /// `ContentCondition::ContentCondition(predicates)`.
    pub fn new(predicates: Vec<Option<Box<P>>>) -> Self {
        Self { predicates }
    }
}

/// Factory function that instantiates a [`ContentCondition`] according to the
/// description `api_condition`, which should be an instance of
/// `declarativeContent.PageStateMatcher` from the Declarative Content API.
/// `predicate_factories` maps attribute names in the API to factories that
/// create the corresponding predicate. Returns `None` and sets `error` when the
/// condition is not valid. `extensions::CreateContentCondition`.
///
/// `error` is read as in C++: when it is not empty before a predicate is
/// created, the condition fails after that predicate.
pub fn create_content_condition<'f, F, E>(
    extension: &E,
    predicate_factories: &BTreeMap<String, &'f F>,
    api_condition: &Value,
    error: &mut String,
) -> Option<ContentCondition<F::Predicate>>
where
    F: ContentPredicateFactory<Extension = E> + ?Sized + 'f,
{
    let Value::Dict(api_condition_dict) = api_condition else {
        *error = EXPECTED_DICTIONARY.to_string();
        return None;
    };

    // Verify that we are dealing with a Condition whose type we understand.
    let Some(instance_type) = api_condition_dict
        .get(INSTANCE_TYPE)
        .and_then(Value::as_str)
    else {
        *error = CONDITION_WITHOUT_INSTANCE_TYPE.to_string();
        return None;
    };
    if instance_type != PAGE_STATE_MATCHER_TYPE {
        *error = EXPECTED_OTHER_CONDITION_TYPE.to_string();
        return None;
    }

    let mut predicates: Vec<Option<Box<F::Predicate>>> = Vec::new();
    for (predicate_name, predicate_value) in api_condition_dict {
        if predicate_name == INSTANCE_TYPE {
            continue;
        }
        match predicate_factories.get(predicate_name) {
            Some(factory) => {
                predicates.push(factory.create_predicate(extension, predicate_value, error));
            }
            None => *error = unknown_condition_attribute(predicate_name),
        }
        if !error.is_empty() {
            return None;
        }
    }
    Some(ContentCondition::new(predicates))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// `TestPredicate`: a predicate with no behaviour of its own. Its id tells
    /// the predicates apart, as the C++ test tells them apart by address.
    #[derive(Debug)]
    struct TestPredicate {
        id: usize,
    }

    static NEXT_PREDICATE_ID: AtomicUsize = AtomicUsize::new(0);

    /// `TestPredicateFactoryGeneratingError`: every predicate fails with the
    /// same error message.
    struct FactoryGeneratingError {
        error: String,
    }

    impl ContentPredicateFactory for FactoryGeneratingError {
        type Predicate = TestPredicate;
        type Extension = ();

        fn create_predicate(
            &self,
            _extension: &(),
            _value: &Value,
            error: &mut String,
        ) -> Option<Box<TestPredicate>> {
            *error = self.error.clone();
            None
        }
    }

    /// `TestPredicateFactoryGeneratingPredicate`: creates a predicate and
    /// remembers it, as the C++ remembers the raw pointer.
    #[derive(Default)]
    struct FactoryGeneratingPredicate {
        created: RefCell<Vec<usize>>,
    }

    impl ContentPredicateFactory for FactoryGeneratingPredicate {
        type Predicate = TestPredicate;
        type Extension = ();

        fn create_predicate(
            &self,
            _extension: &(),
            _value: &Value,
            _error: &mut String,
        ) -> Option<Box<TestPredicate>> {
            let id = NEXT_PREDICATE_ID.fetch_add(1, Ordering::Relaxed);
            self.created.borrow_mut().push(id);
            Some(Box::new(TestPredicate { id }))
        }
    }

    /// `base::test::ParseJson` with its default options.
    fn parse_json(text: &str) -> Value {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::CHROMIUM_EXTENSIONS
        };
        Value::from_json_with(text, options).expect("valid JSON")
    }

    #[test]
    fn unknown_predicate_name() {
        let mut error = String::new();
        let factories: BTreeMap<String, &FactoryGeneratingPredicate> = BTreeMap::new();
        let condition = create_content_condition(
            &(),
            &factories,
            &parse_json(
                r#"{
                "invalid": "foobar",
                "instanceType": "declarativeContent.PageStateMatcher",
            }"#,
            ),
            &mut error,
        );
        assert!(error.contains("Unknown condition attribute"), "{error}");
        assert!(condition.is_none());
    }

    #[test]
    fn predicate_with_error_produces_empty_condition() {
        let factory = FactoryGeneratingError {
            error: "error message".to_string(),
        };
        let mut factories: BTreeMap<String, &FactoryGeneratingError> = BTreeMap::new();
        factories.insert("test_predicate".to_string(), &factory);
        let mut error = String::new();
        let condition = create_content_condition(
            &(),
            &factories,
            &parse_json(
                r#"{
                "test_predicate": "",
                "instanceType": "declarativeContent.PageStateMatcher",
            }"#,
            ),
            &mut error,
        );
        assert_eq!(error, "error message");
        assert!(condition.is_none());
    }

    #[test]
    fn all_specified_predicates_created() {
        let factory1 = FactoryGeneratingPredicate::default();
        let factory2 = FactoryGeneratingPredicate::default();
        let mut factories: BTreeMap<String, &FactoryGeneratingPredicate> = BTreeMap::new();
        factories.insert("test_predicate1".to_string(), &factory1);
        factories.insert("test_predicate2".to_string(), &factory2);
        let mut error = String::new();
        let condition = create_content_condition(
            &(),
            &factories,
            &parse_json(
                r#"{
                "test_predicate1": {},
                "test_predicate2": [],
                "instanceType": "declarativeContent.PageStateMatcher",
            }"#,
            ),
            &mut error,
        )
        .expect("condition");
        assert!(error.is_empty());
        let created1 = factory1.created.borrow().clone();
        let created2 = factory2.created.borrow().clone();
        assert_eq!(created1.len(), 1);
        assert_eq!(created2.len(), 1);
        let mut ids: Vec<usize> = condition
            .predicates
            .iter()
            .map(|predicate| predicate.as_ref().map(|p| p.id).expect("predicate"))
            .collect();
        ids.sort_unstable();
        let mut expected = [created1[0], created2[0]];
        expected.sort_unstable();
        assert_eq!(ids, expected);
    }

    #[test]
    fn value_that_is_not_a_dictionary_is_rejected() {
        let mut error = String::new();
        let factories: BTreeMap<String, &FactoryGeneratingPredicate> = BTreeMap::new();
        let condition =
            create_content_condition(&(), &factories, &Value::String("x".to_string()), &mut error);
        assert_eq!(error, EXPECTED_DICTIONARY);
        assert!(condition.is_none());
    }

    #[test]
    fn condition_without_instance_type_is_rejected() {
        let mut error = String::new();
        let factories: BTreeMap<String, &FactoryGeneratingPredicate> = BTreeMap::new();
        let condition = create_content_condition(
            &(),
            &factories,
            &parse_json(r#"{"test_predicate": {}}"#),
            &mut error,
        );
        assert_eq!(error, CONDITION_WITHOUT_INSTANCE_TYPE);
        assert!(condition.is_none());
    }

    #[test]
    fn other_instance_type_is_rejected() {
        let mut error = String::new();
        let factories: BTreeMap<String, &FactoryGeneratingPredicate> = BTreeMap::new();
        let condition = create_content_condition(
            &(),
            &factories,
            &parse_json(r#"{"instanceType": "declarativeContent.Other"}"#),
            &mut error,
        );
        assert_eq!(error, EXPECTED_OTHER_CONDITION_TYPE);
        assert!(condition.is_none());
    }
}
