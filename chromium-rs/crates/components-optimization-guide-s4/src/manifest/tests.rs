// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/manifest_unittest.cc`.
//!
//! The C++ `ManifestBuilder` and its helpers are in
//! `components/optimization_guide/core/model_execution/configs/manifest_builder.cc`,
//! which is not ported. The helpers the tests use are written here, with the
//! same results.

use super::*;
use chromium_proto::components::optimization_guide::proto::manifest::{
    AdaptationRecipe as PbAdaptation, BaseModelRecipe as PbBaseModel, BaseModelRecipe_BackendType,
    BaseModelRecipe_ModelInterface, BaseModelRecipe_PerformanceHint,
    FileReference as PbFileReference, ModelCategory, ModelId, ModelUiMetadata as PbModelUiMetadata,
    OnDemandComponent as PbComponent, PostprocessedModelRecipe as PbPostprocessed,
    PromptTemplateOverride as PbOverride, SolutionRecipe as PbSolution,
    SolutionRecipe_ServingPolicy,
};

/// `ModelUiMetadata(category, display_name)`.
fn model_ui_metadata(category: ModelCategory, display_name: &str) -> PbModelUiMetadata {
    PbModelUiMetadata {
        category,
        display_name: display_name.to_owned(),
        unknown_fields: Vec::new(),
    }
}

/// `OnDemandComponent(public_key, target_version)`, with the model id and the
/// UI metadata that the four-argument form takes.
fn on_demand_component(public_key: &str, target_version: &str) -> PbComponent {
    PbComponent {
        public_key: public_key.to_owned(),
        target_version: target_version.to_owned(),
        ..Default::default()
    }
}

/// `OnDemandComponent(public_key, target_version, model_id, ui_metadata)`.
fn on_demand_component_with(
    public_key: &str,
    target_version: &str,
    model_id: ModelId,
    ui_metadata: Option<PbModelUiMetadata>,
) -> PbComponent {
    PbComponent {
        model_id,
        ui_metadata,
        ..on_demand_component(public_key, target_version)
    }
}

/// `FileReference(asset_id, relative_path)`.
fn file_reference(asset_id: &str, relative_path: &str) -> PbFileReference {
    PbFileReference {
        asset_id: asset_id.to_owned(),
        relative_path: relative_path.to_owned(),
        unknown_fields: Vec::new(),
    }
}

/// `ManifestFileReference(relative_path)`.
fn manifest_file_reference(relative_path: &str) -> PbFileReference {
    file_reference(K_MANIFEST_ASSET_NAME, relative_path)
}

/// `PromptTemplateOverride(file, template_id, min, max)`. An empty max is not
/// set.
fn prompt_template_override(
    file: PbFileReference,
    template_id: &str,
    min_chrome_version: &str,
    max_chrome_version: &str,
) -> PbOverride {
    PbOverride {
        file: Some(file),
        template_id: template_id.to_owned(),
        min_chrome_version: min_chrome_version.to_owned(),
        max_chrome_version: max_chrome_version.to_owned(),
        unknown_fields: Vec::new(),
    }
}

/// `BaseModelRecipeArgs`.
#[derive(Clone)]
struct BaseModelRecipeArgs {
    backend_type: BaseModelRecipe_BackendType,
    performance_hint: BaseModelRecipe_PerformanceHint,
    supported_ranks: Vec<i32>,
    max_tokens: i32,
    model_interfaces: Vec<BaseModelRecipe_ModelInterface>,
    prompt_template_overrides: Vec<PbOverride>,
}

/// `BaseModelRecipe(weights_file, args)`.
fn base_model_recipe(weights_file: PbFileReference, args: BaseModelRecipeArgs) -> PbBaseModel {
    PbBaseModel {
        weights_file: Some(weights_file),
        backend_type: args.backend_type,
        performance_hint: args.performance_hint,
        supported_adaptation_ranks: args.supported_ranks,
        max_tokens: args.max_tokens,
        model_interfaces: args.model_interfaces,
        prompt_template_overrides: args.prompt_template_overrides,
        unknown_fields: Vec::new(),
    }
}

/// `AdaptationRecipe(base_model_id, weights_file)`.
fn adaptation_recipe(base_model_id: &str, weights_file: PbFileReference) -> PbAdaptation {
    PbAdaptation {
        base_model_recipe_id: base_model_id.to_owned(),
        weights_file: Some(weights_file),
        unknown_fields: Vec::new(),
    }
}

/// `PostprocessedModelRecipe(base_model_id, postprocessor_model_id)`.
fn postprocessed_model_recipe(
    base_model_id: &str,
    postprocessor_model_id: &str,
) -> PbPostprocessed {
    PbPostprocessed {
        base_model_recipe_id: base_model_id.to_owned(),
        postprocessor_model_recipe_id: postprocessor_model_id.to_owned(),
        unknown_fields: Vec::new(),
    }
}

/// `SolutionRecipe(model_recipe_id, config_file, serving_policy)`.
fn solution_recipe(
    model_recipe_id: &str,
    config_file: PbFileReference,
    serving_policy: SolutionRecipe_ServingPolicy,
) -> PbSolution {
    PbSolution {
        model_recipe_id: model_recipe_id.to_owned(),
        config_file: Some(config_file),
        serving_policy,
        unknown_fields: Vec::new(),
    }
}

/// `SolutionRecipe(model_recipe_id, config_file)` with the policy unset.
fn solution_recipe_unspecified(model_recipe_id: &str, config_file: PbFileReference) -> PbSolution {
    solution_recipe(
        model_recipe_id,
        config_file,
        SolutionRecipe_ServingPolicy::SERVING_POLICY_UNSPECIFIED,
    )
}

/// `DeviceUseCase`: a device category and a use case name.
#[derive(Clone)]
struct DeviceUseCase {
    device: DeviceCategory,
    use_case: String,
}

fn use_case(device: DeviceCategory, name: &str) -> DeviceUseCase {
    DeviceUseCase {
        device,
        use_case: name.to_owned(),
    }
}

/// `ManifestBuilder`.
#[derive(Clone, Default)]
struct ManifestBuilder {
    manifest: pb::Manifest,
}

impl ManifestBuilder {
    fn new() -> Self {
        Self::default()
    }

    fn add_component(mut self, name: &str, component: PbComponent) -> Self {
        self.manifest
            .assets
            .get_or_insert_with(Default::default)
            .on_demand_components
            .insert(name.to_owned(), component);
        self
    }

    fn add_base_model(mut self, name: &str, recipe: PbBaseModel) -> Self {
        self.recipes_mut()
            .base_models
            .insert(name.to_owned(), recipe);
        self
    }

    fn add_adaptation(mut self, name: &str, recipe: PbAdaptation) -> Self {
        self.recipes_mut()
            .adaptations
            .insert(name.to_owned(), recipe);
        self
    }

    fn add_postprocessed(mut self, name: &str, recipe: PbPostprocessed) -> Self {
        self.recipes_mut()
            .postprocessed_models
            .insert(name.to_owned(), recipe);
        self
    }

    fn add_solution(mut self, name: &str, recipe: PbSolution) -> Self {
        self.recipes_mut().solutions.insert(name.to_owned(), recipe);
        self
    }

    /// `Add(DeviceUseCase, solution_recipe_id)`.
    fn add_use_case(mut self, device_use_case: DeviceUseCase, solution_recipe_id: &str) -> Self {
        self.manifest
            .category_configs
            .entry(device_use_case.device.to_string())
            .or_default()
            .use_cases
            .entry(device_use_case.use_case)
            .or_default()
            .solution_recipe_id = solution_recipe_id.to_owned();
        self
    }

    /// `Add(DeviceUseCase, SolutionRecipe)`: the solution is named
    /// `<device>_<use case>_solution`.
    fn add_use_case_solution(self, device_use_case: DeviceUseCase, recipe: PbSolution) -> Self {
        let recipe_id = format!(
            "{}_{}_solution",
            device_use_case.device, device_use_case.use_case
        );
        self.add_solution(&recipe_id, recipe)
            .add_use_case(device_use_case, &recipe_id)
    }

    fn recipes_mut(&mut self) -> &mut pb::Recipes {
        self.manifest.recipes.get_or_insert_with(Default::default)
    }

    fn build(self) -> pb::Manifest {
        self.manifest
    }
}

/// `GenericRecipeArgs`: the same values for every test, with the overrides given.
fn generic_recipe_args(prompt_template_overrides: Vec<PbOverride>) -> BaseModelRecipeArgs {
    BaseModelRecipeArgs {
        backend_type: BaseModelRecipe_BackendType::BACKEND_TYPE_CPU,
        performance_hint: BaseModelRecipe_PerformanceHint::PERFORMANCE_HINT_FASTEST_INFERENCE,
        supported_ranks: vec![1],
        max_tokens: 1024,
        model_interfaces: Vec::new(),
        prompt_template_overrides,
    }
}

/// `GenericRecipeArgs()`.
fn generic_args() -> BaseModelRecipeArgs {
    generic_recipe_args(Vec::new())
}

/// A manifest that defines some valid elements of each type, so that the tests
/// can reference them.
fn valid_manifest(prompt_template_overrides: Vec<PbOverride>) -> ManifestBuilder {
    ManifestBuilder::new()
        .add_component("valid_component", on_demand_component("valid_key", "1.0"))
        .add_base_model(
            "valid_base",
            base_model_recipe(
                file_reference("valid_component", "valid_base.bin"),
                generic_recipe_args(prompt_template_overrides),
            ),
        )
        .add_adaptation(
            "valid_adaptation",
            adaptation_recipe(
                "valid_base",
                file_reference("valid_component", "valid_adaptation.bin"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "feature"),
            solution_recipe_unspecified(
                "valid_base",
                file_reference(K_MANIFEST_ASSET_NAME, "cpu_config.pb"),
            ),
        )
}

fn valid_manifest_default() -> ManifestBuilder {
    valid_manifest(Vec::new())
}

/// `CreateCpuManifest(builder, chrome_version)` with the given features and
/// histograms.
fn create_cpu_manifest_with(
    builder: ManifestBuilder,
    chrome_version: &str,
    features: &FeatureList,
    histograms: &Histograms,
) -> Result<Manifest, ParseError> {
    Manifest::create_for_testing(
        Path::new(""),
        builder.build(),
        DeviceCategory::Cpu,
        &Version::parse(chrome_version),
        features,
        histograms,
    )
}

/// `CreateCpuManifest(builder)` with the default version and no features.
fn create_cpu_manifest(builder: ManifestBuilder) -> Result<Manifest, ParseError> {
    create_cpu_manifest_with(
        builder,
        "160.0.0.0",
        &FeatureList::default(),
        &Histograms::default(),
    )
}

const SKIP_REASON_HISTOGRAM: &str = "OnDeviceModel.PromptTemplate.ManifestOverrideSkipReason";

/// `ManifestTest::ManifestDeviceCategory`.
#[test]
fn manifest_device_category() {
    assert_eq!(DeviceCategory::GpuHighTier.to_string(), "gpu_high_tier");
    assert_eq!(DeviceCategory::GpuLowTier.to_string(), "gpu_low_tier");
    assert_eq!(DeviceCategory::Cpu.to_string(), "cpu");
}

#[test]
fn valid_manifest_is_ok() {
    let result = create_cpu_manifest(valid_manifest_default());
    assert!(result.is_ok());
}

#[test]
fn invalid_with_duplicate_asset_id() {
    let result = create_cpu_manifest(
        valid_manifest_default().add_component("manifest", on_demand_component("bar_key", "1.0")),
    );
    assert_eq!(result.err(), Some(ParseError::DuplicateIdentifier));
}

#[test]
fn invalid_with_duplicate_model_recipe_id() {
    let base_foo = || {
        valid_manifest_default().add_base_model(
            "foo",
            base_model_recipe(
                file_reference("valid_component", "valid_base.bin"),
                generic_args(),
            ),
        )
    };
    let result = create_cpu_manifest(base_foo().add_adaptation(
        "foo",
        adaptation_recipe(
            "valid_base",
            file_reference("valid_component", "valid_adaptation.bin"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::DuplicateIdentifier));

    let result = create_cpu_manifest(base_foo().add_postprocessed(
        "foo",
        postprocessed_model_recipe("valid_base", "valid_base"),
    ));
    assert_eq!(result.err(), Some(ParseError::DuplicateIdentifier));
}

#[test]
fn invalid_with_missing_solution_reference() {
    let result = create_cpu_manifest(valid_manifest_default().add_use_case(
        use_case(DeviceCategory::Cpu, "use_case"),
        "missing_solution",
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_solution(
        "foo",
        solution_recipe_unspecified(
            "missing_base",
            file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_solution(
        "foo",
        solution_recipe_unspecified(
            "valid_base",
            file_reference("missing_component", "config.pb"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_base_model(
        "foo",
        base_model_recipe(
            file_reference("missing_component", "valid_base.bin"),
            generic_args(),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_adaptation(
        "foo",
        adaptation_recipe(
            "valid_base",
            file_reference("missing_component", "valid_adaptation.bin"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_adaptation(
        "foo",
        adaptation_recipe(
            "missing_base",
            file_reference("valid_component", "valid_adaptation.bin"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_postprocessed(
        "foo",
        postprocessed_model_recipe("missing_base", "valid_base"),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_postprocessed(
        "foo",
        postprocessed_model_recipe("valid_base", "missing_postprocessor"),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_postprocessed(
        "foo",
        postprocessed_model_recipe("valid_base", "valid_adaptation"),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));
}

#[test]
fn invalid_with_disallowed_asset_placement() {
    let result = create_cpu_manifest(valid_manifest_default().add_base_model(
        "manifest_base",
        base_model_recipe(
            file_reference(K_MANIFEST_ASSET_NAME, "weights.bin"),
            generic_args(),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_adaptation(
        "manifest_adaptation",
        adaptation_recipe(
            "valid_base",
            file_reference(K_MANIFEST_ASSET_NAME, "adapt.bin"),
        ),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));

    let result = create_cpu_manifest(valid_manifest_default().add_solution(
        "non_manifest_config_solution",
        solution_recipe_unspecified("valid_base", file_reference("valid_component", "config.pb")),
    ));
    assert_eq!(result.err(), Some(ParseError::MissingIdentifier));
}

/// The postprocessor manifest shared by the two feature tests.
fn postprocessor_builder() -> ManifestBuilder {
    valid_manifest_default()
        .add_component(
            "polisher_component",
            on_demand_component("polisher_key", "1.0"),
        )
        .add_base_model(
            "polisher_base",
            base_model_recipe(
                file_reference("polisher_component", "polisher.bin"),
                generic_args(),
            ),
        )
        .add_postprocessed(
            "postprocessed_model",
            postprocessed_model_recipe("valid_base", "polisher_base"),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "speech_feature"),
            solution_recipe_unspecified(
                "postprocessed_model",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        )
}

#[test]
fn postprocessor_model_excluded_when_feature_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_WEB_SPEECH_POLISHER_MODEL, false);
    let result = create_cpu_manifest_with(
        postprocessor_builder(),
        "160.0.0.0",
        &features,
        &Histograms::default(),
    );
    let manifest = result.expect("manifest");
    let recipes = manifest.get_recipes();
    assert!(!recipes
        .postprocessed_models
        .contains_key("postprocessed_model"));
    assert!(!recipes.base_models.contains_key("polisher_base"));
    assert!(!manifest
        .get_assets()
        .on_demand_components
        .contains_key("polisher_component"));
    assert_eq!(
        recipes.solutions["cpu_speech_feature_solution"].model_recipe_id,
        "valid_base"
    );
    let required = manifest
        .get_required_assets("speech_feature")
        .expect("required");
    let expected: HashSet<String> = [K_MANIFEST_ASSET_NAME, "valid_component"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(*required, expected);
}

#[test]
fn postprocessor_model_included_when_feature_enabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_WEB_SPEECH_POLISHER_MODEL, true);
    let result = create_cpu_manifest_with(
        postprocessor_builder(),
        "160.0.0.0",
        &features,
        &Histograms::default(),
    );
    let manifest = result.expect("manifest");
    let recipes = manifest.get_recipes();
    assert!(recipes
        .postprocessed_models
        .contains_key("postprocessed_model"));
    assert!(recipes.base_models.contains_key("polisher_base"));
    assert!(manifest
        .get_assets()
        .on_demand_components
        .contains_key("polisher_component"));
    assert_eq!(
        recipes.solutions["cpu_speech_feature_solution"].model_recipe_id,
        "postprocessed_model"
    );
    let required = manifest
        .get_required_assets("speech_feature")
        .expect("required");
    let expected: HashSet<String> = [
        K_MANIFEST_ASSET_NAME,
        "valid_component",
        "polisher_component",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(*required, expected);
}

#[test]
fn invalid_with_conflicting_on_demand_components() {
    let builder = valid_manifest_default()
        .add_component("foo", on_demand_component("foo_key", "1.0"))
        .add_component("bar", on_demand_component("foo_key", "1.0"))
        .add_base_model(
            "foo_base",
            base_model_recipe(file_reference("foo", "foo.bin"), generic_args()),
        )
        .add_base_model(
            "bar_base",
            base_model_recipe(file_reference("bar", "bar.bin"), generic_args()),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "foo_feature"),
            solution_recipe_unspecified(
                "foo_base",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "bar_feature"),
            solution_recipe_unspecified(
                "bar_base",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        );
    let result = create_cpu_manifest(builder);
    assert_eq!(result.err(), Some(ParseError::ConflictingComponent));
}

#[test]
fn valid_with_conflicting_component_for_different_devices() {
    let builder = valid_manifest_default()
        .add_component("foo", on_demand_component("foo_key", "1.0"))
        .add_component("bar", on_demand_component("foo_key", "1.0"))
        .add_base_model(
            "foo_base",
            base_model_recipe(file_reference("foo", "foo.bin"), generic_args()),
        )
        .add_base_model(
            "bar_base",
            base_model_recipe(file_reference("bar", "bar.bin"), generic_args()),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "foo_feature"),
            solution_recipe_unspecified(
                "foo_base",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::GpuHighTier, "bar_feature"),
            solution_recipe_unspecified(
                "bar_base",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        );
    assert!(create_cpu_manifest(builder).is_ok());
}

#[test]
fn get_asset_by_id_and_use_cases_requiring_asset() {
    let builder = valid_manifest_default()
        .add_component("second_component", on_demand_component("second_key", "2.0"))
        .add_adaptation(
            "second_adaptation",
            adaptation_recipe(
                "valid_base",
                file_reference("second_component", "second_adapt.bin"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "second_feature"),
            solution_recipe_unspecified(
                "second_adaptation",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        );
    let manifest = create_cpu_manifest(builder).expect("manifest");
    let comp = manifest
        .get_asset_by_id("valid_component")
        .expect("component");
    assert_eq!(comp.public_key, "valid_key");
    assert_eq!(comp.target_version, "1.0");
    assert!(manifest.get_asset_by_id("non_existent_component").is_none());
    let mut used = manifest.get_use_cases_requiring_asset("valid_component");
    used.sort();
    assert_eq!(
        used,
        vec!["feature".to_string(), "second_feature".to_string()]
    );
    assert_eq!(
        manifest.get_use_cases_requiring_asset("second_component"),
        vec!["second_feature".to_string()]
    );
    assert!(manifest
        .get_use_cases_requiring_asset("unknown_asset")
        .is_empty());
}

#[test]
fn base_model_recipe_model_interfaces() {
    let builder = valid_manifest_default()
        .add_base_model(
            "multi_interface_base",
            base_model_recipe(
                file_reference("valid_component", "multi.bin"),
                BaseModelRecipeArgs {
                    model_interfaces: vec![
                        BaseModelRecipe_ModelInterface::MODEL_INTERFACE_LANGUAGE,
                        BaseModelRecipe_ModelInterface::MODEL_INTERFACE_DECISION,
                    ],
                    ..generic_args()
                },
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "multi_feature"),
            solution_recipe_unspecified(
                "multi_interface_base",
                file_reference(K_MANIFEST_ASSET_NAME, "cpu_config.pb"),
            ),
        );
    let manifest = create_cpu_manifest(builder).expect("manifest");
    assert!(manifest.get_recipes().base_models["valid_base"]
        .model_interfaces
        .is_empty());
    assert_eq!(
        manifest.get_recipes().base_models["multi_interface_base"].model_interfaces,
        vec![
            BaseModelRecipe_ModelInterface::MODEL_INTERFACE_LANGUAGE,
            BaseModelRecipe_ModelInterface::MODEL_INTERFACE_DECISION,
        ]
    );
}

#[test]
fn get_required_assets_for_solution() {
    let builder = valid_manifest_default()
        .add_component("adapt_component", on_demand_component("adapt_key", "1.0"))
        .add_component("gpu_component", on_demand_component("gpu_key", "1.0"))
        .add_adaptation(
            "multi_asset_adaptation",
            adaptation_recipe("valid_base", file_reference("adapt_component", "adapt.bin")),
        )
        .add_solution(
            "cpu_solution",
            solution_recipe_unspecified(
                "multi_asset_adaptation",
                file_reference(K_MANIFEST_ASSET_NAME, "config.pb"),
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::Cpu, "multi_asset_feature"),
            "cpu_solution",
        )
        .add_base_model(
            "gpu_base",
            base_model_recipe(
                file_reference("gpu_component", "gpu_base.bin"),
                generic_args(),
            ),
        )
        .add_solution(
            "gpu_only_solution",
            solution_recipe_unspecified(
                "gpu_base",
                file_reference(K_MANIFEST_ASSET_NAME, "gpu_config.pb"),
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::GpuHighTier, "gpu_feature"),
            "gpu_only_solution",
        );
    let manifest = create_cpu_manifest(builder).expect("manifest");
    let cpu_assets = manifest
        .get_required_assets_for_solution("cpu_solution")
        .expect("cpu assets");
    let expected: HashSet<String> = [K_MANIFEST_ASSET_NAME, "adapt_component", "valid_component"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(*cpu_assets, expected);
    assert!(manifest
        .get_required_assets_for_solution("unknown_solution")
        .is_none());
    assert!(manifest
        .get_required_assets_for_solution("gpu_only_solution")
        .is_none());
}

#[test]
fn invalid_with_ui_metadata_category_missing_display_name() {
    let builder = valid_manifest_default().add_component(
        "missing_name",
        on_demand_component_with(
            "missing_name_key",
            "1.0",
            ModelId::MODEL_ID_SUMMARIZER_SMALL_EXPERT,
            Some(model_ui_metadata(
                ModelCategory::MODEL_CATEGORY_SUMMARIZING,
                "",
            )),
        ),
    );
    let result = create_cpu_manifest(builder);
    assert_eq!(result.err(), Some(ParseError::InvalidUiMetadata));
}

#[test]
fn patches_legacy_ui_metadata() {
    let builder = valid_manifest_default()
        .add_component(
            "nano_v3_gpu_component",
            on_demand_component("nano_key", "1.0"),
        )
        .add_component(
            "classifier_component",
            on_demand_component("classifier_key", "1.0"),
        )
        .add_component(
            "explicit_hidden",
            on_demand_component_with("hidden_key", "1.0", ModelId::MODEL_ID_GEMMA_4, None),
        )
        .add_component(
            "future_category",
            on_demand_component_with(
                "future_key",
                "1.0",
                ModelId::MODEL_ID_V3_NANO_CPU,
                Some(model_ui_metadata(ModelCategory(99), "Future")),
            ),
        )
        .add_base_model(
            "nano_base",
            base_model_recipe(
                file_reference("nano_v3_gpu_component", "n.bin"),
                generic_args(),
            ),
        )
        .add_base_model(
            "classifier_base",
            base_model_recipe(
                file_reference("classifier_component", "c.bin"),
                generic_args(),
            ),
        )
        .add_base_model(
            "hidden_base",
            base_model_recipe(file_reference("explicit_hidden", "h.bin"), generic_args()),
        )
        .add_base_model(
            "future_base",
            base_model_recipe(file_reference("future_category", "f.bin"), generic_args()),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "nano_feature"),
            solution_recipe_unspecified("nano_base", file_reference(K_MANIFEST_ASSET_NAME, "c.pb")),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "classifier_feature"),
            solution_recipe_unspecified(
                "classifier_base",
                file_reference(K_MANIFEST_ASSET_NAME, "c.pb"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "hidden_feature"),
            solution_recipe_unspecified(
                "hidden_base",
                file_reference(K_MANIFEST_ASSET_NAME, "c.pb"),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::Cpu, "future_feature"),
            solution_recipe_unspecified(
                "future_base",
                file_reference(K_MANIFEST_ASSET_NAME, "c.pb"),
            ),
        );
    let manifest = create_cpu_manifest(builder).expect("manifest");

    let nano = manifest
        .get_asset_by_id("nano_v3_gpu_component")
        .expect("nano");
    assert_eq!(
        nano.ui_metadata().category,
        ModelCategory::MODEL_CATEGORY_GENERAL_PURPOSE
    );
    assert_eq!(nano.ui_metadata().display_name, "Gemini Nano");
    let nano_ui = get_manifest_ui_metadata(nano).expect("nano ui");
    assert_eq!(nano_ui.category, OnDeviceModelCategory::GeneralPurpose);
    assert_eq!(nano_ui.display_name, "Gemini Nano");

    let classifier = manifest
        .get_asset_by_id("classifier_component")
        .expect("classifier");
    assert!(get_manifest_ui_metadata(classifier).is_none());

    let hidden = manifest.get_asset_by_id("explicit_hidden").expect("hidden");
    assert!(get_manifest_ui_metadata(hidden).is_none());

    let future = manifest.get_asset_by_id("future_category").expect("future");
    assert!(get_manifest_ui_metadata(future).is_none());
}

#[test]
fn invalid_with_missing_or_malformed_target_version() {
    for bad_version in [
        "",
        "uninstalling",
        "invalid",
        "2026.4.*",
        "01.0",
        "2026.04.01.0",
        "0",
        "0.0",
        "0.0.0.0",
    ] {
        let result = create_cpu_manifest(valid_manifest_default().add_component(
            "bad_version_asset",
            on_demand_component("bad_key", bad_version),
        ));
        assert_eq!(
            result.err(),
            Some(ParseError::InvalidTargetVersion),
            "target version {bad_version:?}"
        );
    }
}

/// The manifest of the quarantine test, built with the features given.
fn quarantine_manifest(features: &FeatureList) -> Result<Manifest, ParseError> {
    let builder = valid_manifest_default()
        .add_solution(
            "manifest_quarantined_solution",
            solution_recipe(
                "valid_base",
                file_reference(K_MANIFEST_ASSET_NAME, "q_config.pb"),
                SolutionRecipe_ServingPolicy::SERVING_POLICY_QUARANTINED,
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::Cpu, "quarantined_feature"),
            "manifest_quarantined_solution",
        )
        .add_solution(
            "allowed_solution",
            solution_recipe(
                "valid_base",
                file_reference(K_MANIFEST_ASSET_NAME, "a_config.pb"),
                SolutionRecipe_ServingPolicy::SERVING_POLICY_ALLOWED,
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::Cpu, "allowed_feature"),
            "allowed_solution",
        )
        .add_solution(
            "other_solution",
            solution_recipe(
                "valid_base",
                file_reference(K_MANIFEST_ASSET_NAME, "o_config.pb"),
                SolutionRecipe_ServingPolicy::SERVING_POLICY_ALLOWED,
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::Cpu, "other_feature"),
            "other_solution",
        )
        .add_solution(
            "gpu_only_solution",
            solution_recipe_unspecified(
                "valid_base",
                file_reference(K_MANIFEST_ASSET_NAME, "gpu_config.pb"),
            ),
        )
        .add_use_case(
            use_case(DeviceCategory::GpuHighTier, "gpu_feature"),
            "gpu_only_solution",
        );
    create_cpu_manifest_with(builder, "160.0.0.0", features, &Histograms::default())
}

#[test]
fn quarantine_by_manifest_policy_and_finch_param() {
    let manifest = quarantine_manifest(&FeatureList::default()).expect("manifest");
    assert!(manifest.is_solution_quarantined("manifest_quarantined_solution"));
    assert!(!manifest.is_solution_quarantined("cpu_feature_solution"));
    assert!(!manifest.is_solution_quarantined("allowed_solution"));
    assert!(!manifest.is_solution_quarantined("other_solution"));
    assert!(!manifest.is_solution_quarantined("gpu_only_solution"));

    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_QUARANTINE, true);
    features.set_param(
        &ON_DEVICE_MODEL_QUARANTINE,
        "solution_recipe_ids",
        " unknown_id , cpu_feature_solution , allowed_solution , gpu_only_solution , other_unknown",
    );
    let finch_quarantined = quarantine_manifest(&features).expect("manifest");
    assert!(finch_quarantined.is_solution_quarantined("manifest_quarantined_solution"));
    assert!(finch_quarantined.is_solution_quarantined("cpu_feature_solution"));
    assert!(finch_quarantined.is_solution_quarantined("allowed_solution"));
    assert!(!finch_quarantined.is_solution_quarantined("gpu_only_solution"));
    assert!(!finch_quarantined.is_solution_quarantined("other_solution"));
}

#[test]
fn quarantine_param_trims_only_ascii_whitespace() {
    // The C++ TRIM_WHITESPACE trims ASCII whitespace only, so a no-break space
    // stays part of the id and the solution is not quarantined.
    let mut features = FeatureList::default();
    features.set_enabled(&ON_DEVICE_MODEL_QUARANTINE, true);
    features.set_param(
        &ON_DEVICE_MODEL_QUARANTINE,
        "solution_recipe_ids",
        "\t\u{a0}gpu_only_solution\u{a0},\r\ncpu_feature_solution\x0b,",
    );
    let manifest = quarantine_manifest(&features).expect("manifest");
    assert!(!manifest.is_solution_quarantined("gpu_only_solution"));
    assert!(manifest.is_solution_quarantined("cpu_feature_solution"));
}

#[test]
fn prompt_template_override_matches_exact_and_wildcard_bounds() {
    let builder = valid_manifest(vec![prompt_template_override(
        manifest_file_reference("gemma4.jinja"),
        "gemma4_v1",
        "160.0.0.0",
        "160.*",
    )]);
    for matching_version in ["160.0.0.0", "160.0.7500.12", "160.99.9999.99"] {
        let result = create_cpu_manifest_with(
            builder.clone(),
            matching_version,
            &FeatureList::default(),
            &Histograms::default(),
        );
        let manifest = result.unwrap_or_else(|_| panic!("{matching_version}"));
        let selected = manifest.get_prompt_template_override("valid_base");
        let selected = selected.unwrap_or_else(|| panic!("{matching_version}"));
        assert_eq!(selected.template_id, "gemma4_v1");
        assert_eq!(
            selected.file.as_ref().map(|f| f.asset_id.as_str()),
            Some(K_MANIFEST_ASSET_NAME)
        );
        assert_eq!(
            selected.file.as_ref().map(|f| f.relative_path.as_str()),
            Some("gemma4.jinja")
        );
    }
    for non_matching_version in ["159.0.9999.99", "161.0.0.0"] {
        let manifest = create_cpu_manifest_with(
            builder.clone(),
            non_matching_version,
            &FeatureList::default(),
            &Histograms::default(),
        )
        .expect("manifest");
        assert!(
            manifest
                .get_prompt_template_override("valid_base")
                .is_none(),
            "{non_matching_version}"
        );
    }

    let exact_builder = valid_manifest(vec![prompt_template_override(
        manifest_file_reference("exact.jinja"),
        "exact_v1",
        "160.0.100.0",
        "160.0.100.5",
    )]);
    let at_max = create_cpu_manifest_with(
        exact_builder.clone(),
        "160.0.100.5",
        &FeatureList::default(),
        &Histograms::default(),
    )
    .expect("manifest");
    assert_eq!(
        at_max
            .get_prompt_template_override("valid_base")
            .map(|o| o.template_id.as_str()),
        Some("exact_v1")
    );
    assert!(at_max
        .get_prompt_template_override("unknown_base")
        .is_none());
    let above_max = create_cpu_manifest_with(
        exact_builder,
        "160.0.100.6",
        &FeatureList::default(),
        &Histograms::default(),
    )
    .expect("manifest");
    assert!(above_max
        .get_prompt_template_override("valid_base")
        .is_none());
}

#[test]
fn prompt_template_override_unbounded_max_matches_future_versions() {
    let builder = valid_manifest(vec![prompt_template_override(
        manifest_file_reference("gemma4.jinja"),
        "gemma4_v1",
        "160.0.0.0",
        "",
    )]);
    let below = create_cpu_manifest_with(
        builder.clone(),
        "159.99.9999.99",
        &FeatureList::default(),
        &Histograms::default(),
    )
    .expect("manifest");
    assert!(below.get_prompt_template_override("valid_base").is_none());
    for matching_version in ["160.0.0.0", "160.0.7500.12", "161.0.0.0", "200.5.0.1"] {
        let manifest = create_cpu_manifest_with(
            builder.clone(),
            matching_version,
            &FeatureList::default(),
            &Histograms::default(),
        )
        .expect("manifest");
        let selected = manifest
            .get_prompt_template_override("valid_base")
            .expect(matching_version);
        assert_eq!(selected.template_id, "gemma4_v1");
    }
}

#[test]
fn prompt_template_override_first_matching_wins() {
    let builder = valid_manifest(vec![
        prompt_template_override(
            manifest_file_reference("m159.jinja"),
            "tmpl_m159",
            "159.0.0.0",
            "159.*",
        ),
        prompt_template_override(
            manifest_file_reference("m160_first.jinja"),
            "tmpl_m160_first",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("m160_second.jinja"),
            "tmpl_m160_second",
            "160.0.0.0",
            "161.*",
        ),
    ]);
    let manifest = create_cpu_manifest_with(
        builder,
        "160.0.500.0",
        &FeatureList::default(),
        &Histograms::default(),
    )
    .expect("manifest");
    let selected = manifest
        .get_prompt_template_override("valid_base")
        .expect("selected");
    assert_eq!(selected.template_id, "tmpl_m160_first");
    assert_eq!(
        manifest.get_recipes().base_models["valid_base"]
            .prompt_template_overrides
            .len(),
        1
    );
}

#[test]
fn prompt_template_override_invalid_entries_skipped_without_error() {
    let histograms = Histograms::default();
    let builder = valid_manifest(vec![
        prompt_template_override(manifest_file_reference("a.jinja"), "", "160.0.0.0", "160.*"),
        prompt_template_override(
            file_reference("missing_asset", "a.jinja"),
            "missing_asset_id",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            file_reference("valid_component", "a.jinja"),
            "component_asset_id",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference(""),
            "empty_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("../escape.jinja"),
            "parent_traversal",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("/abs.jinja"),
            "abs_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("\\abs.jinja"),
            "win_root_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("C:abs.jinja"),
            "win_drive_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("dir\\a.jinja"),
            "win_sep_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("a\0b.jinja"),
            "nul_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("caf\u{e9}.jinja"),
            "non_ascii_path",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("b.jinja"),
            "missing_min",
            "",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("c.jinja"),
            "malformed_min",
            "160.*.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("c2.jinja"),
            "malformed_max",
            "160.0.0.0",
            "160.*.0",
        ),
        prompt_template_override(
            manifest_file_reference("d.jinja"),
            "inverted",
            "161.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("e.jinja"),
            "inverted_wild",
            "160.2.*",
            "160.1.*",
        ),
        prompt_template_override(
            manifest_file_reference("templates/good.jinja"),
            "good_v1",
            "160.0.0.0",
            "160.*",
        ),
    ]);
    let manifest =
        create_cpu_manifest_with(builder, "160.0.10.0", &FeatureList::default(), &histograms)
            .expect("manifest");
    let selected = manifest
        .get_prompt_template_override("valid_base")
        .expect("selected");
    assert_eq!(selected.template_id, "good_v1");
    assert_eq!(
        selected.file.as_ref().map(|f| f.relative_path.as_str()),
        Some("templates/good.jinja")
    );

    let name = SKIP_REASON_HISTOGRAM;
    assert_eq!(histograms.total(name), 16);
    let reason = |r: PromptTemplateOverrideSkipReason| i64::from(r as i32);
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::EmptyTemplateId)
        ),
        1
    );
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::UnsupportedAssetId)
        ),
        2
    );
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::InvalidRelativePath)
        ),
        8
    );
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::MissingMinVersion)
        ),
        1
    );
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::MalformedBounds)
        ),
        2
    );
    assert_eq!(
        histograms.count(
            name,
            reason(PromptTemplateOverrideSkipReason::InvertedBounds)
        ),
        2
    );
}

#[test]
fn prompt_template_override_invalid_entries_after_match_still_recorded() {
    let histograms = Histograms::default();
    let builder = valid_manifest(vec![
        prompt_template_override(
            manifest_file_reference("m160.jinja"),
            "good_v1",
            "160.0.0.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("bad.jinja"),
            "bad_after",
            "160.*.0",
            "160.*",
        ),
        prompt_template_override(
            manifest_file_reference("empty_id.jinja"),
            "",
            "161.0.0.0",
            "",
        ),
        prompt_template_override(
            manifest_file_reference("m160_second.jinja"),
            "good_v2",
            "160.0.0.0",
            "",
        ),
    ]);
    let manifest =
        create_cpu_manifest_with(builder, "160.0.10.0", &FeatureList::default(), &histograms)
            .expect("manifest");
    let selected = manifest
        .get_prompt_template_override("valid_base")
        .expect("selected");
    assert_eq!(selected.template_id, "good_v1");

    let name = SKIP_REASON_HISTOGRAM;
    assert_eq!(histograms.total(name), 2);
    assert_eq!(
        histograms.count(
            name,
            i64::from(PromptTemplateOverrideSkipReason::MalformedBounds as i32)
        ),
        1
    );
    assert_eq!(
        histograms.count(
            name,
            i64::from(PromptTemplateOverrideSkipReason::EmptyTemplateId as i32)
        ),
        1
    );
}

#[test]
fn prompt_template_override_unsupported_asset_id_not_included_in_assets() {
    let histograms = Histograms::default();
    let builder = valid_manifest(vec![prompt_template_override(
        file_reference("tmpl_component", "m160.jinja"),
        "m160_tmpl",
        "160.0.0.0",
        "160.*",
    )])
    .add_component("tmpl_component", on_demand_component("valid_key", "2.0"));
    let manifest =
        create_cpu_manifest_with(builder, "160.0.1.0", &FeatureList::default(), &histograms)
            .expect("manifest");
    assert!(manifest
        .get_prompt_template_override("valid_base")
        .is_none());
    assert!(!manifest
        .get_assets()
        .on_demand_components
        .contains_key("tmpl_component"));
    let required = manifest.get_required_assets("feature").expect("required");
    let expected: HashSet<String> = [K_MANIFEST_ASSET_NAME, "valid_component"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(*required, expected);
    let name = SKIP_REASON_HISTOGRAM;
    assert_eq!(
        histograms.samples(name),
        vec![i64::from(
            PromptTemplateOverrideSkipReason::UnsupportedAssetId as i32
        )]
    );
}

#[test]
fn prompt_template_override_unreachable_base_model_ignored() {
    let histograms = Histograms::default();
    let builder = valid_manifest_default()
        .add_component("gpu_component", on_demand_component("gpu_key", "1.0"))
        .add_component(
            "gpu_tmpl_component",
            on_demand_component("gpu_tmpl_key", "1.0"),
        )
        .add_base_model(
            "gpu_base",
            base_model_recipe(
                file_reference("gpu_component", "gpu_base.bin"),
                generic_recipe_args(vec![
                    prompt_template_override(
                        file_reference("nonexistent", "bad.jinja"),
                        "",
                        "161.0.0.0",
                        "160.*",
                    ),
                    prompt_template_override(
                        file_reference("gpu_tmpl_component", "/abs.jinja"),
                        "gpu_bad",
                        "160.0.0.0",
                        "160.*",
                    ),
                    prompt_template_override(
                        manifest_file_reference("templates/gpu.jinja"),
                        "gpu_good",
                        "160.0.0.0",
                        "",
                    ),
                ]),
            ),
        )
        .add_use_case_solution(
            use_case(DeviceCategory::GpuHighTier, "feature"),
            solution_recipe_unspecified(
                "gpu_base",
                file_reference(K_MANIFEST_ASSET_NAME, "gpu_config.pb"),
            ),
        );
    let manifest =
        create_cpu_manifest_with(builder, "160.0.1.0", &FeatureList::default(), &histograms)
            .expect("manifest");
    assert!(manifest.get_prompt_template_override("gpu_base").is_none());
    assert!(!manifest
        .get_assets()
        .on_demand_components
        .contains_key("gpu_component"));
    assert!(!manifest
        .get_assets()
        .on_demand_components
        .contains_key("gpu_tmpl_component"));
    assert_eq!(histograms.total(SKIP_REASON_HISTOGRAM), 0);
}
