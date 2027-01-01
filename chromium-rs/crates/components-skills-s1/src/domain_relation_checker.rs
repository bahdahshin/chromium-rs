// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/domain_matching/domain_relation_checker.h`
//! and `.cc`.
//!
//! The checker asks the [`AffiliationService`] for affiliations, PSL
//! extensions and grouping info, and combines the answers. The service answers
//! through callbacks that run later, on the same thread. Each callback holds a
//! `Weak` reference to the checker, so that it does nothing once the checker is
//! gone, as the C++ weak pointers do. Results are posted to the [`TaskQueue`]
//! where the C++ posts them to the current sequence. The answers of the service
//! are posted too, before the checker uses them, so that a service that answers
//! at once does not call back into the checker while the service is borrowed.
//!
//! The C++ keeps a reference to the [`AffiliationService`] and to the
//! `UrlEnv` parts (IDNA and the public suffix list). Here they are `Rc`s, so
//! that the callbacks can be `'static`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_affiliations_s1::affiliation_service::AffiliationService;
use components_affiliations_s1::match_type::{or_assign_optional, MatchType};
use components_regional_capabilities_s1::affiliation_utils::{
    is_extended_public_suffix_domain_match, AffiliatedFacets, FacetUri, GroupedFacets,
    PslExtensions,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::SuffixSet;
use third_party_api::icu::Idna;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

/// The callback that receives the check result, or `None` if there is no
/// relation.
pub type MatchCallback = Box<dyn FnOnce(Option<MatchType>)>;

/// Collects the `count` results of the callbacks of a `BarrierCallback`, and
/// runs the final callback with their combined match.
struct Barrier {
    expected: usize,
    results: Vec<Option<MatchType>>,
    done: Option<MatchCallback>,
}

/// `CombineMatches`: the union of the matches that are set. `None` when no
/// match is set.
fn combine_matches(results: &[Option<MatchType>]) -> Option<MatchType> {
    let mut combined_match = None;
    for match_type in results.iter().copied().flatten() {
        or_assign_optional(&mut combined_match, match_type);
    }
    combined_match
}

/// Returns a callback that counts as one of the `count` results of `barrier`.
fn barrier_slot(barrier: &Rc<RefCell<Barrier>>) -> MatchCallback {
    let barrier = Rc::clone(barrier);
    Box::new(move |match_type: Option<MatchType>| {
        let finished = {
            let mut state = barrier.borrow_mut();
            state.results.push(match_type);
            if state.results.len() == state.expected {
                state
                    .done
                    .take()
                    .map(|done| (done, combine_matches(&state.results)))
            } else {
                None
            }
        };
        if let Some((done, combined)) = finished {
            done(combined);
        }
    })
}

/// `affiliations::DomainRelationChecker`.
pub struct DomainRelationChecker {
    idna: Rc<dyn Idna>,
    suffixes: Rc<dyn SuffixSet>,
    affiliation_service: Rc<RefCell<dyn AffiliationService>>,
    task_queue: TaskQueue,
}

impl DomainRelationChecker {
    /// The C++ constructor takes the `AffiliationService`, which must outlive
    /// the checker. The `UrlEnv` parts are taken here too, as the C++ uses the
    /// global URL functions.
    pub fn new(
        idna: Rc<dyn Idna>,
        suffixes: Rc<dyn SuffixSet>,
        affiliation_service: Rc<RefCell<dyn AffiliationService>>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            idna,
            suffixes,
            affiliation_service,
            task_queue,
        }
    }

    fn env(&self) -> UrlEnv<'_> {
        UrlEnv::new(&*self.idna, &*self.suffixes)
    }

    /// `FacetURI::FromPotentiallyInvalidSpec(tuple.Serialize())`.
    fn facet_uri(&self, tuple: &SchemeHostPort) -> FacetUri {
        FacetUri::from_potentially_invalid_spec(&self.env(), &tuple.serialize())
    }

    /// Checks the relationship between `origin_1` and `origin_2`. The result
    /// is delivered through `result_cb` on a later task.
    ///
    /// The service may be asked for `origin_1`, even if it is not in the cache.
    pub fn check(self: &Rc<Self>, origin_1: &Origin, origin_2: &Origin, result_cb: MatchCallback) {
        if origin_1.is_same_origin_with(origin_2) {
            self.task_queue
                .post(move || result_cb(Some(MatchType::EXACT)));
            return;
        }
        if origin_1.opaque() || origin_2.opaque() {
            self.task_queue.post(move || result_cb(None));
            return;
        }
        self.check_affiliations(
            origin_1.get_tuple_or_precursor_tuple_if_opaque().clone(),
            origin_2.get_tuple_or_precursor_tuple_if_opaque().clone(),
            result_cb,
        );
    }

    /// The overload for `SchemeHostPort` tuples, which are checked by exact
    /// equality, and not by the origin rules.
    pub fn check_scheme_host_port(
        self: &Rc<Self>,
        tuple_1: &SchemeHostPort,
        tuple_2: &SchemeHostPort,
        result_cb: MatchCallback,
    ) {
        if tuple_1 == tuple_2 {
            self.task_queue
                .post(move || result_cb(Some(MatchType::EXACT)));
            return;
        }
        self.check_affiliations(tuple_1.clone(), tuple_2.clone(), result_cb);
    }

    fn check_affiliations(
        self: &Rc<Self>,
        tuple_1: SchemeHostPort,
        tuple_2: SchemeHostPort,
        result_cb: MatchCallback,
    ) {
        let uri = self.facet_uri(&tuple_1);
        let weak = Rc::downgrade(self);
        let queue = self.task_queue.clone();
        self.affiliation_service
            .borrow_mut()
            .get_affiliations_and_branding(
                &uri,
                Box::new(move |origin_1_affiliations: &AffiliatedFacets, success| {
                    let origin_1_affiliations = origin_1_affiliations.clone();
                    queue.post(move || {
                        if let Some(this) = weak.upgrade() {
                            this.on_affiliations_availability_checked(
                                &tuple_1,
                                &tuple_2,
                                result_cb,
                                &origin_1_affiliations,
                                success,
                            );
                        }
                    });
                }),
            );
    }

    fn on_affiliations_availability_checked(
        self: &Rc<Self>,
        tuple_1: &SchemeHostPort,
        tuple_2: &SchemeHostPort,
        result_cb: MatchCallback,
        origin_1_affiliations: &AffiliatedFacets,
        success: bool,
    ) {
        if success {
            self.on_cache_updated(
                tuple_1,
                tuple_2,
                Some(origin_1_affiliations.clone()),
                result_cb,
            );
            return;
        }
        let facets = vec![self.facet_uri(tuple_1), self.facet_uri(tuple_2)];
        let weak = Rc::downgrade(self);
        let queue = self.task_queue.clone();
        let tuple_1 = tuple_1.clone();
        let tuple_2 = tuple_2.clone();
        self.affiliation_service
            .borrow_mut()
            .update_affiliations_and_branding(
                &facets,
                Box::new(move || {
                    queue.post(move || {
                        if let Some(this) = weak.upgrade() {
                            this.on_cache_updated(&tuple_1, &tuple_2, None, result_cb);
                        }
                    });
                }),
            );
    }

    /// Runs once the cache has been updated for both origins. Three answers
    /// are collected: the affiliations, the PSL extensions and the grouping.
    fn on_cache_updated(
        self: &Rc<Self>,
        tuple_1: &SchemeHostPort,
        tuple_2: &SchemeHostPort,
        origin_1_affiliations: Option<AffiliatedFacets>,
        result_cb: MatchCallback,
    ) {
        let barrier = Rc::new(RefCell::new(Barrier {
            expected: 3,
            results: Vec::new(),
            done: Some(result_cb),
        }));
        if let Some(affiliations) = origin_1_affiliations {
            self.on_affiliations_retrieved(tuple_2, barrier_slot(&barrier), &affiliations, true);
        } else {
            let weak = Rc::downgrade(self);
            let queue = self.task_queue.clone();
            let tuple_2 = tuple_2.clone();
            let slot = barrier_slot(&barrier);
            let uri = self.facet_uri(tuple_1);
            self.affiliation_service
                .borrow_mut()
                .get_affiliations_and_branding(
                    &uri,
                    Box::new(move |affiliations: &AffiliatedFacets, success| {
                        let affiliations = affiliations.clone();
                        queue.post(move || {
                            if let Some(this) = weak.upgrade() {
                                this.on_affiliations_retrieved(
                                    &tuple_2,
                                    slot,
                                    &affiliations,
                                    success,
                                );
                            }
                        });
                    }),
                );
        }

        // The answers of the service are posted to the queue, so that they
        // never run inside the service call that holds its borrow.
        let weak = Rc::downgrade(self);
        let queue = self.task_queue.clone();
        let (psl_tuple_1, psl_tuple_2) = (tuple_1.clone(), tuple_2.clone());
        let slot = barrier_slot(&barrier);
        self.affiliation_service
            .borrow_mut()
            .get_psl_extensions(Box::new(move |psl_extensions: Vec<String>| {
                queue.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.on_psl_extensions_retrieved(
                            &psl_tuple_1,
                            &psl_tuple_2,
                            slot,
                            psl_extensions,
                        );
                    }
                });
            }));

        let weak = Rc::downgrade(self);
        let queue = self.task_queue.clone();
        let tuple_2 = tuple_2.clone();
        let slot = barrier_slot(&barrier);
        let uri = self.facet_uri(tuple_1);
        self.affiliation_service.borrow_mut().get_grouping_info(
            vec![uri],
            Box::new(move |groups: &[GroupedFacets]| {
                let groups = groups.to_vec();
                queue.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.on_grouping_info_retrieved(&tuple_2, slot, &groups);
                    }
                });
            }),
        );
    }

    fn on_affiliations_retrieved(
        &self,
        tuple_2: &SchemeHostPort,
        callback: MatchCallback,
        origin_1_affiliations: &AffiliatedFacets,
        success: bool,
    ) {
        if !success {
            callback(None);
            return;
        }
        let target_uri = self.facet_uri(tuple_2);
        let is_affiliated = origin_1_affiliations
            .iter()
            .any(|facet| facet.uri == target_uri);
        callback(is_affiliated.then_some(MatchType::AFFILIATED));
    }

    fn on_psl_extensions_retrieved(
        &self,
        tuple_1: &SchemeHostPort,
        tuple_2: &SchemeHostPort,
        callback: MatchCallback,
        psl_extensions: Vec<String>,
    ) {
        // The PSL extensions are compared as bytes, as they are in the C++
        // `flat_set<std::string>`.
        let psl_extensions_set: PslExtensions =
            psl_extensions.into_iter().map(String::into_bytes).collect();
        let env = self.env();
        let psl_match = is_extended_public_suffix_domain_match(
            &env,
            &tuple_1.get_url(&env.url()),
            &tuple_2.get_url(&env.url()),
            &psl_extensions_set,
        );
        callback(psl_match.then_some(MatchType::PSL));
    }

    /// # Panics
    ///
    /// If the service does not return exactly one group. The C++ `CHECK_EQ`
    /// does the same, as the info was requested for one facet.
    fn on_grouping_info_retrieved(
        &self,
        tuple_2: &SchemeHostPort,
        callback: MatchCallback,
        origin_1_groups: &[GroupedFacets],
    ) {
        let [group] = origin_1_groups else {
            panic!(
                "grouping info was requested for one facet, got {} groups",
                origin_1_groups.len()
            );
        };
        let target_uri = self.facet_uri(tuple_2);
        let is_grouped = group.facets.iter().any(|facet| facet.uri == target_uri);
        callback(is_grouped.then_some(MatchType::GROUPED));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use components_affiliations_s1::affiliation_service::{
        AffiliationService, ChangePasswordUrlCallback, ChangePasswordUrlMatch, GroupsCallback,
        ResultCallback,
    };
    use components_affiliations_s1::affiliation_source::AffiliationSource;
    use components_feature_engagement_s1::keyed_service::KeyedService;
    use components_regional_capabilities_s1::affiliation_utils::{
        AffiliatedFacets, Facet, FacetBrandingInfo, FacetUri, GroupedFacets,
    };
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_s2::gurl::GURL;
    use url_s3::origin::Origin;
    use url_s3::scheme_host_port::SchemeHostPort;

    use super::*;

    /// The IDNA for ASCII hosts. Every host in these tests is ASCII, so it
    /// only has to accept them.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
        }
    }

    /// The public suffix list for these tests: `com`. The PSL extensions come
    /// from the fake service instead.
    fn suffixes() -> Rc<dyn SuffixSet> {
        Rc::new(RuleList::new(&["com"], &[]))
    }

    /// `FakeAffiliationService` of `fake_affiliation_service.cc`. Its answers
    /// are posted to the task queue, as the C++ posts them.
    struct FakeAffiliationService {
        queue: TaskQueue,
        affiliation_groups: Vec<AffiliatedFacets>,
        grouped_facets: Vec<GroupedFacets>,
        psl_extensions: Vec<String>,
        cache: Vec<FacetUri>,
        /// Whether the answers are given at once, inside the call, instead of
        /// being posted. A service may do that, and the checker must cope.
        answer_at_once: bool,
    }

    impl FakeAffiliationService {
        fn new(queue: TaskQueue) -> Self {
            Self {
                queue,
                affiliation_groups: Vec::new(),
                grouped_facets: Vec::new(),
                psl_extensions: Vec::new(),
                cache: Vec::new(),
                answer_at_once: false,
            }
        }

        fn answer(&self, answer: impl FnOnce() + 'static) {
            if self.answer_at_once {
                answer();
            } else {
                self.queue.post(answer);
            }
        }

        fn add_affiliation_group(&mut self, group: AffiliatedFacets, add_to_cache: bool) {
            if add_to_cache {
                for facet in &group {
                    self.cache.push(facet.uri.clone());
                }
            }
            self.affiliation_groups.push(group);
        }

        fn add_grouped_facets(&mut self, group: GroupedFacets, add_to_cache: bool) {
            if add_to_cache {
                for facet in &group.facets {
                    self.cache.push(facet.uri.clone());
                }
            }
            self.grouped_facets.push(group);
        }

        fn set_psl_extensions(&mut self, psl_extensions: Vec<String>) {
            self.psl_extensions = psl_extensions;
        }

        fn set_answer_at_once(&mut self, answer_at_once: bool) {
            self.answer_at_once = answer_at_once;
        }
    }

    impl KeyedService for FakeAffiliationService {}

    impl AffiliationService for FakeAffiliationService {
        fn fetch_change_password_url(&mut self, _url: &GURL, callback: ChangePasswordUrlCallback) {
            self.answer(move || {
                callback(Some(ChangePasswordUrlMatch::new(
                    GURL::default(),
                    Vec::new(),
                    Default::default(),
                )))
            });
        }

        fn get_affiliations_and_branding(
            &mut self,
            facet_uri: &FacetUri,
            result_callback: ResultCallback,
        ) {
            if !self.cache.contains(facet_uri) {
                self.answer(move || result_callback(&AffiliatedFacets::new(), false));
                return;
            }
            for group in &self.affiliation_groups {
                if group.iter().any(|facet| facet.uri == *facet_uri) {
                    let group = group.clone();
                    self.answer(move || result_callback(&group, true));
                    return;
                }
            }
            // No seeded group matches: a single-element group with the queried
            // facet itself, so that the facet always finds itself.
            let self_group = vec![Facet::new(
                facet_uri.clone(),
                FacetBrandingInfo::default(),
                GURL::default(),
                Vec::new(),
            )];
            self.answer(move || result_callback(&self_group, true));
        }

        fn prefetch(
            &mut self,
            _facet_uri: &FacetUri,
            _keep_fresh_until: chromium_base::time::Time,
        ) {
        }

        fn cancel_prefetch(
            &mut self,
            _facet_uri: &FacetUri,
            _keep_fresh_until: chromium_base::time::Time,
        ) {
        }

        fn keep_prefetch_for_facets(&mut self, _facet_uris: Vec<FacetUri>) {}

        fn trim_unused_cache(&mut self, _facet_uris: Vec<FacetUri>) {}

        fn get_grouping_info(&mut self, facet_uris: Vec<FacetUri>, callback: GroupsCallback) {
            let mut result = Vec::with_capacity(facet_uris.len());
            for facet_uri in &facet_uris {
                let mut matched_group = GroupedFacets {
                    facets: vec![Facet::new(
                        facet_uri.clone(),
                        FacetBrandingInfo::default(),
                        GURL::default(),
                        Vec::new(),
                    )],
                    branding_info: FacetBrandingInfo::default(),
                };
                for group in &self.grouped_facets {
                    if group.facets.iter().any(|facet| facet.uri == *facet_uri) {
                        matched_group = group.clone();
                        break;
                    }
                }
                result.push(matched_group);
            }
            self.answer(move || callback(&result));
        }

        fn get_psl_extensions(&mut self, callback: Box<dyn FnOnce(Vec<String>)>) {
            let psl_extensions = self.psl_extensions.clone();
            self.answer(move || callback(psl_extensions));
        }

        fn update_affiliations_and_branding(
            &mut self,
            facets: &[FacetUri],
            callback: Box<dyn FnOnce()>,
        ) {
            for facet in facets {
                self.cache.push(facet.clone());
            }
            self.answer(callback);
        }

        fn register_source(&mut self, _source: Box<dyn AffiliationSource>) {}
    }

    /// The test fixture: a checker over a fake service, and the task queue
    /// that runs the answers.
    struct Fixture {
        queue: TaskQueue,
        service: Rc<RefCell<FakeAffiliationService>>,
        checker: Rc<DomainRelationChecker>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let service = Rc::new(RefCell::new(FakeAffiliationService::new(queue.clone())));
            let shared: Rc<RefCell<dyn AffiliationService>> = service.clone();
            let checker = Rc::new(DomainRelationChecker::new(
                Rc::new(AsciiIdna),
                suffixes(),
                shared,
                queue.clone(),
            ));
            Self {
                queue,
                service,
                checker,
            }
        }

        /// Checks two origins, and returns the result once the queue is idle.
        fn check_origins(&self, origin_1: &Origin, origin_2: &Origin) -> Option<MatchType> {
            let result = Rc::new(Cell::new(None::<Option<MatchType>>));
            let sink = Rc::clone(&result);
            self.checker.check(
                origin_1,
                origin_2,
                Box::new(move |match_type| sink.set(Some(match_type))),
            );
            self.queue.run_until_idle();
            result.get().expect("the check finished")
        }

        fn check_tuples(
            &self,
            tuple_1: &SchemeHostPort,
            tuple_2: &SchemeHostPort,
        ) -> Option<MatchType> {
            let result = Rc::new(Cell::new(None::<Option<MatchType>>));
            let sink = Rc::clone(&result);
            self.checker.check_scheme_host_port(
                tuple_1,
                tuple_2,
                Box::new(move |match_type| sink.set(Some(match_type))),
            );
            self.queue.run_until_idle();
            result.get().expect("the check finished")
        }
    }

    fn origin(url: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &url_parse_s1::gurl(url))
    }

    fn facet(spec: &str) -> Facet {
        Facet::new(
            FacetUri::from_canonical_spec(spec.as_bytes()),
            FacetBrandingInfo::default(),
            GURL::default(),
            Vec::new(),
        )
    }

    #[test]
    fn exact_match() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://example.com")
            ),
            Some(MatchType::EXACT)
        );
    }

    #[test]
    fn mismatch_cache_miss() {
        // example.com is not in the cache. The check updates the cache, and
        // then finds no relation.
        let fixture = Fixture::new();
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://different.com")
            ),
            None
        );
    }

    #[test]
    fn affiliated_match_cache_miss() {
        let fixture = Fixture::new();
        let group = vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ];
        fixture
            .service
            .borrow_mut()
            .add_affiliation_group(group, false);
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://affiliated.com")
            ),
            Some(MatchType::AFFILIATED)
        );
    }

    #[test]
    fn psl_match_cache_miss() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.check_origins(
                &origin("https://a.example.com"),
                &origin("https://b.example.com")
            ),
            Some(MatchType::PSL)
        );
    }

    #[test]
    fn mismatch_private_registry() {
        // If private-registry.com is a PSL extension, then user1 and user2 under
        // it are not a PSL match.
        let fixture = Fixture::new();
        fixture
            .service
            .borrow_mut()
            .set_psl_extensions(vec!["private-registry.com".to_owned()]);
        assert_eq!(
            fixture.check_origins(
                &origin("https://user1.private-registry.com"),
                &origin("https://user2.private-registry.com"),
            ),
            None
        );
    }

    #[test]
    fn grouped_match_cache_miss() {
        let fixture = Fixture::new();
        let group = GroupedFacets {
            facets: vec![facet("https://example.com"), facet("https://grouped.com")],
            branding_info: FacetBrandingInfo::default(),
        };
        fixture
            .service
            .borrow_mut()
            .add_grouped_facets(group, false);
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://grouped.com")
            ),
            Some(MatchType::GROUPED)
        );
    }

    #[test]
    fn mixed_match_cache_miss() {
        // a.example.com and b.example.com are affiliated, and they are a PSL
        // match because they share example.com.
        let fixture = Fixture::new();
        let group = vec![
            facet("https://a.example.com"),
            facet("https://b.example.com"),
        ];
        fixture
            .service
            .borrow_mut()
            .add_affiliation_group(group, false);
        assert_eq!(
            fixture.check_origins(
                &origin("https://a.example.com"),
                &origin("https://b.example.com")
            ),
            Some(MatchType::AFFILIATED | MatchType::PSL)
        );
    }

    #[test]
    fn affiliated_match_cache_hit() {
        let fixture = Fixture::new();
        let group = vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ];
        fixture
            .service
            .borrow_mut()
            .add_affiliation_group(group, true);
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://affiliated.com")
            ),
            Some(MatchType::AFFILIATED)
        );
    }

    #[test]
    fn answers_given_at_once_do_not_reenter_the_service() {
        // The service answers inside the call that holds its borrow. The
        // checker posts the answers, so both the cache miss and the cache hit
        // finish.
        let fixture = Fixture::new();
        fixture.service.borrow_mut().set_answer_at_once(true);
        let group = vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ];
        fixture
            .service
            .borrow_mut()
            .add_affiliation_group(group, false);
        assert_eq!(
            fixture.check_origins(
                &origin("https://example.com"),
                &origin("https://affiliated.com")
            ),
            Some(MatchType::AFFILIATED)
        );
    }

    #[test]
    fn scheme_host_port_overload() {
        let fixture = Fixture::new();
        let group = vec![
            facet("https://example.com"),
            facet("https://affiliated.com"),
        ];
        fixture
            .service
            .borrow_mut()
            .add_affiliation_group(group, true);
        let idna = AsciiIdna;
        let tuple_1 = SchemeHostPort::new(&idna, b"https", b"example.com", 443);
        let tuple_2 = SchemeHostPort::new(&idna, b"https", b"affiliated.com", 443);
        assert_eq!(
            fixture.check_tuples(&tuple_1, &tuple_2),
            Some(MatchType::AFFILIATED)
        );
    }

    #[test]
    fn scheme_host_port_overload_exact_match() {
        let fixture = Fixture::new();
        let idna = AsciiIdna;
        let tuple_1 = SchemeHostPort::new(&idna, b"https", b"example.com", 443);
        let tuple_2 = SchemeHostPort::new(&idna, b"https", b"example.com", 443);
        assert_eq!(
            fixture.check_tuples(&tuple_1, &tuple_2),
            Some(MatchType::EXACT)
        );
    }

    #[test]
    fn opaque_origin_mismatch() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.check_origins(&Origin::new(), &origin("https://example.com")),
            None
        );
    }
}
