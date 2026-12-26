// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/ort/model_editor.{h,cc}`.
//!
//! The C++ calls the ONNX Runtime C API through global functions. Here those
//! calls are the [`OrtBackend`] trait, which the caller implements. Each method
//! is one of the calls that the C++ makes, and each returns the status message
//! on failure. The C++ `CHECK_STATUS` is `LOG(FATAL)` on a failed call, and here
//! it is a `panic!`. Every `CHECK` of the C++ is an `assert!`.
//!
//! The C++ `base::cstring_view` names are `&str`s. The C++ passes `c_str()` to
//! ORT, which stops at the first NUL byte, so the names are cut at the first NUL
//! before they are used, as in the C++.
//!
//! `ExternalWeightsManager` is an `OrtAllocator` in the C++, defined outside this
//! slice. Only its `CreateInitializer` method is taken, as the
//! [`ExternalWeightsManager`] trait.
//!
//! `WebnnToOnnxDataType` and `WebnnToOnnxShape` are defined in `ort_data_type.cc`,
//! outside this slice. They are methods of [`OrtBackend`].

use std::collections::{BTreeMap, BTreeSet};

use crate::operand_descriptor::OperandDescriptor;
use crate::webnn_constant_operand::WebNnConstantOperand;

/// Domain of the default operators (`kOrtDefaultDomain`).
pub const ORT_DEFAULT_DOMAIN: &str = "";
/// Domain "com.microsoft" (`kMSDomain`). It is required by the EPContext op for
/// exporting the compiled model.
pub const MS_DOMAIN: &str = "com.microsoft";
/// Domain "com.ms.internal.nhwc" (`kMSInternalNhwcDomain`). It has the operators
/// that are compatible with NHWC layout, and the WebGPU EP needs it.
pub const MS_INTERNAL_NHWC_DOMAIN: &str = "com.ms.internal.nhwc";
/// Domain "com.microsoft.nchwc" (`kMSNchwcDomain`). It is required when the
/// optimization level is "ENABLE_ALL".
pub const MS_NCHWC_DOMAIN: &str = "com.microsoft.nchwc";
/// Domain "com.microsoft.dml" (`kMSDmlDomain`). The DirectML EP needs it for
/// some fused operators.
pub const MS_DML_DOMAIN: &str = "com.microsoft.dml";

/// The opset version of the default domain (`kOrtOpsetVersion`).
pub const ORT_OPSET_VERSION: i32 = 21;
/// The opset version of "com.microsoft" (`kEPContextOpsetVersion`).
pub const EP_CONTEXT_OPSET_VERSION: i32 = 1;
/// The opset version of "com.ms.internal.nhwc". It is the default one, since the
/// domain has the same operators, in NHWC layout.
pub const MS_INTERNAL_NHWC_DOMAIN_OPSET_VERSION: i32 = ORT_OPSET_VERSION;
/// The opset version of "com.microsoft.nchwc" (`kMSNchwcDomainOpsetVersion`).
pub const MS_NCHWC_DOMAIN_OPSET_VERSION: i32 = 1;
/// The opset version of "com.microsoft.dml" (`kMSDmlDomainOpsetVersion`).
pub const MS_DML_DOMAIN_OPSET_VERSION: i32 = 1;

/// The smallest initializer, in bytes, that is added as external data. An
/// initializer smaller than this might be used for shape inference, which does
/// not support external data (`kMinExternalDataSize`).
pub const MIN_EXTERNAL_DATA_SIZE: usize = 128;

/// `ModelEditor::OrtOpAttrData`: the value of an attribute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OrtOpAttrData<'a> {
    /// An integer attribute.
    Int(i64),
    /// A float attribute.
    Float(f32),
    /// A string attribute, given by its length, as in C++.
    String(&'a str),
    /// A list of integers.
    Ints(&'a [i64]),
    /// A list of floats.
    Floats(&'a [f32]),
    /// A list of strings.
    Strings(&'a [&'a str]),
}

/// `ExternalWeightsManager::CreateInitializer`: keeps the weights, and makes an
/// initializer that refers to them.
pub trait ExternalWeightsManager {
    /// The ORT value of an initializer.
    type Value;
    /// `ONNXTensorElementDataType`.
    type ElementType: Copy + PartialEq;

    /// Creates an initializer with external data. The weights are kept until ORT
    /// releases them.
    fn create_initializer(
        &mut self,
        data: Box<[u8]>,
        shape: &[i64],
        data_type: Self::ElementType,
    ) -> Self::Value;
}

/// The ORT calls that the model editor makes. Each handle is released by its own
/// type's `Drop`, which the C++ does with `ScopedOrt*`.
pub trait OrtBackend {
    /// `ONNXTensorElementDataType`.
    type ElementType: Copy + PartialEq;
    /// `OrtValue`, for an initializer.
    type Value;
    /// `OrtValueInfo`.
    type ValueInfo;
    /// `OrtGraph`.
    type Graph;
    /// `OrtNode`.
    type Node;
    /// `OrtOpAttr`.
    type OpAttr;
    /// `OrtModel`.
    type Model;
    /// The external weights of a model.
    type ExternalWeights: ExternalWeightsManager<
        Value = Self::Value,
        ElementType = Self::ElementType,
    >;

    /// `WebnnToOnnxDataType`.
    fn webnn_to_onnx_data_type(
        &self,
        data_type: crate::operand_descriptor::OperandDataType,
    ) -> Self::ElementType;

    /// `WebnnToOnnxShape`.
    fn webnn_to_onnx_shape(&self, shape: &[u32]) -> Vec<i64>;

    /// `new ExternalWeightsManager()`.
    fn create_external_weights_manager(&self) -> Self::ExternalWeights;

    /// `CreateGraph`.
    fn create_graph(&self) -> Result<Self::Graph, String>;

    /// `CreateOrtValueInfo`: the type and shape of a graph value, with its name.
    fn create_value_info(
        &self,
        name: &str,
        data_type: Self::ElementType,
        shape: &[i64],
    ) -> Result<Self::ValueInfo, String>;

    /// Makes an initializer tensor of `shape` and `data_type`. The bytes are
    /// zeroed, and [`Self::tensor_data_mut`] gives them.
    fn create_tensor(
        &self,
        data_type: Self::ElementType,
        shape: &[i64],
    ) -> Result<Self::Value, String>;

    /// `GetTensorMutableData` and `GetTensorSizeInBytes`: the bytes of a tensor.
    /// The bytes are empty for a tensor with a zero dimension.
    fn tensor_data_mut<'v>(&self, value: &'v mut Self::Value) -> Result<&'v mut [u8], String>;

    /// `AddInitializerToGraph`. The graph takes the initializer.
    fn add_initializer_to_graph(
        &self,
        graph: &mut Self::Graph,
        name: &str,
        initializer: Self::Value,
        data_is_external: bool,
    ) -> Result<(), String>;

    /// `CreateOpAttr`.
    fn create_op_attr(&self, name: &str, data: &OrtOpAttrData<'_>) -> Result<Self::OpAttr, String>;

    /// `CreateNode`. The node takes the attributes. `None` in `inputs` or
    /// `outputs` is an omitted optional value.
    fn create_node(
        &self,
        op_type: &str,
        domain: &str,
        node_name: &str,
        inputs: &[Option<&str>],
        outputs: &[Option<&str>],
        attributes: Vec<Self::OpAttr>,
    ) -> Result<Self::Node, String>;

    /// `AddNodeToGraph`. The graph takes the node.
    fn add_node_to_graph(&self, graph: &mut Self::Graph, node: Self::Node) -> Result<(), String>;

    /// `SetGraphInputs`. The graph takes the values.
    fn set_graph_inputs(
        &self,
        graph: &mut Self::Graph,
        inputs: Vec<Self::ValueInfo>,
    ) -> Result<(), String>;

    /// `SetGraphOutputs`. The graph takes the values.
    fn set_graph_outputs(
        &self,
        graph: &mut Self::Graph,
        outputs: Vec<Self::ValueInfo>,
    ) -> Result<(), String>;

    /// `CreateModel`, with one opset per domain.
    fn create_model(&self, domains: &[&str], opset_versions: &[i32])
        -> Result<Self::Model, String>;

    /// `AddGraphToModel`. The model takes the graph.
    fn add_graph_to_model(&self, model: &mut Self::Model, graph: Self::Graph)
        -> Result<(), String>;
}

/// `ModelEditor::ModelInfo`: the model that is built, and the names of its
/// inputs and outputs.
pub struct ModelInfo<B: OrtBackend> {
    // The C++ declares `external_weights_manager` before `model`, so that C++
    // destroys the model first: ORT calls the manager to release the external
    // weights while the model is destroyed. Rust drops the fields in the order
    // they are declared, so `model` is declared first here, and the manager is
    // dropped after it.
    /// The model. It is null until the model is built.
    pub model: Option<B::Model>,
    /// The external weights of the model.
    pub external_weights_manager: B::ExternalWeights,
    /// The operand name of each input, to the name of the ONNX input.
    pub operand_input_name_to_onnx_input_name: BTreeMap<String, String>,
    /// The operand name of each output, to the name of the ONNX output.
    pub operand_output_name_to_onnx_output_name: BTreeMap<String, String>,
}

impl<B: OrtBackend> ModelInfo<B> {
    /// `ModelInfo()`, which creates the external weights manager.
    pub fn new(backend: &B) -> Self {
        Self {
            external_weights_manager: backend.create_external_weights_manager(),
            model: None,
            operand_input_name_to_onnx_input_name: BTreeMap::new(),
            operand_output_name_to_onnx_output_name: BTreeMap::new(),
        }
    }
}

/// `webnn::ort::ModelEditor`: builds an ONNX model from WebNN operands.
pub struct ModelEditor<B: OrtBackend> {
    backend: B,
    inputs: Vec<B::ValueInfo>,
    outputs: Vec<B::ValueInfo>,
    // `graph` is declared before `model_info`, as the C++ declares `model_info_`
    // before `graph_`. The C++ destroys the graph first, and ORT then calls the
    // external weights manager to release the weights that the graph uses. Rust
    // drops the fields in declaration order, so the graph is dropped first here.
    // `None` once the graph has been given to the model.
    graph: Option<B::Graph>,
    // `None` once the model has been built and taken.
    model_info: Option<Box<ModelInfo<B>>>,
    has_built: bool,
    // Names of the graph inputs and of the node outputs computed from at least
    // one graph input. It relies on nodes being added in topological order.
    graph_input_dependent_values: BTreeSet<String>,
    operand_input_name_to_onnx_input_name_map: Vec<(String, String)>,
    operand_output_name_to_onnx_output_name_map: Vec<(String, String)>,
}

/// The bytes of `name` up to its first NUL, as `c_str()` gives them.
fn c_str(name: &str) -> &str {
    name.split('\0').next().unwrap_or_default()
}

/// `CHECK_STATUS`: a failed ORT call is fatal.
///
/// # Panics
///
/// Panics with the status message if `result` is an error.
fn check_status<T>(result: Result<T, String>) -> T {
    match result {
        Ok(value) => value,
        Err(message) => panic!("ORT call failed: {message}"),
    }
}

/// The graph of an editor. It is taken once the model is built.
///
/// # Panics
///
/// Panics if the graph was already given to the model.
fn graph_of<G>(graph: &mut Option<G>) -> &mut G {
    match graph.as_mut() {
        Some(graph) => graph,
        None => panic!("the graph was already given to the model"),
    }
}

/// The model info of an editor. It is taken once the model is built.
///
/// # Panics
///
/// Panics if the model info was already taken.
fn model_info_of<B: OrtBackend>(model_info: &mut Option<Box<ModelInfo<B>>>) -> &mut ModelInfo<B> {
    match model_info.as_mut() {
        Some(model_info) => model_info,
        None => panic!("the model was already built"),
    }
}

/// `ModelEditor::CreateOrtValueInfo`.
fn create_ort_value_info<B: OrtBackend>(
    backend: &B,
    name: &str,
    descriptor: &OperandDescriptor,
) -> B::ValueInfo {
    let data_type = backend.webnn_to_onnx_data_type(descriptor.data_type());
    let shape = backend.webnn_to_onnx_shape(descriptor.shape());
    check_status(backend.create_value_info(name, data_type, &shape))
}

/// Builds a map from pairs. As `base::flat_map` does, the first of two equal
/// keys is kept.
fn to_flat_map(pairs: Vec<(String, String)>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (key, value) in pairs {
        map.entry(key).or_insert(value);
    }
    map
}

impl<B: OrtBackend> ModelEditor<B> {
    /// `ModelEditor()`: makes an empty graph.
    ///
    /// # Panics
    ///
    /// Panics if the ORT graph cannot be created.
    pub fn new(backend: B) -> Self {
        let model_info = Box::new(ModelInfo::new(&backend));
        let graph = check_status(backend.create_graph());
        Self {
            backend,
            inputs: Vec::new(),
            outputs: Vec::new(),
            model_info: Some(model_info),
            graph: Some(graph),
            has_built: false,
            graph_input_dependent_values: BTreeSet::new(),
            operand_input_name_to_onnx_input_name_map: Vec::new(),
            operand_output_name_to_onnx_output_name_map: Vec::new(),
        }
    }

    /// `AddInput`: adds a graph input. `input_name` is the name of the operand,
    /// which the C++ `CHECK`s to be present.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, if `input_name` is `None`, or if an ORT call
    /// fails.
    pub fn add_input(
        &mut self,
        name: &str,
        descriptor: &OperandDescriptor,
        input_name: Option<&str>,
    ) {
        assert!(!self.has_built);
        let name = c_str(name);
        let value_info = create_ort_value_info(&self.backend, name, descriptor);
        self.inputs.push(value_info);
        self.graph_input_dependent_values.insert(name.to_owned());
        let Some(input_name) = input_name else {
            panic!("an input operand has no name");
        };
        self.operand_input_name_to_onnx_input_name_map
            .push((input_name.to_owned(), name.to_owned()));
    }

    /// `AddOutput`: adds a graph output. `output_name` is the name of the operand,
    /// which the C++ `CHECK`s to be present.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, if `output_name` is `None`, or if an ORT call
    /// fails.
    pub fn add_output(
        &mut self,
        name: &str,
        descriptor: &OperandDescriptor,
        output_name: Option<&str>,
    ) {
        assert!(!self.has_built);
        let name = c_str(name);
        let value_info = create_ort_value_info(&self.backend, name, descriptor);
        self.outputs.push(value_info);
        let Some(output_name) = output_name else {
            panic!("an output operand has no name");
        };
        self.operand_output_name_to_onnx_output_name_map
            .push((output_name.to_owned(), name.to_owned()));
    }

    /// `AddInitializer(name, constant_operand)`: adds a constant. A constant of at
    /// least [`MIN_EXTERNAL_DATA_SIZE`] bytes is added as external data, and its
    /// bytes move into the model.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, or if an ORT call fails.
    pub fn add_initializer_constant(&mut self, name: &str, mut constant: WebNnConstantOperand) {
        assert!(!self.has_built);
        let name = c_str(name);
        let use_external_data = constant.byte_span().len() >= MIN_EXTERNAL_DATA_SIZE;
        let data_type = self
            .backend
            .webnn_to_onnx_data_type(constant.descriptor().data_type());
        let int64_shape = self
            .backend
            .webnn_to_onnx_shape(constant.descriptor().shape());
        if use_external_data {
            let data = constant.take_data();
            self.add_initializer_as_external_data(name, data_type, &int64_shape, data);
        } else {
            self.add_initializer_as_raw_data(name, data_type, &int64_shape, constant.byte_span());
        }
    }

    /// `AddInitializer(name, data_type, shape, data)`: adds an initializer that
    /// the caller builds, directly in the ONNX model. An initializer of at least
    /// [`MIN_EXTERNAL_DATA_SIZE`] bytes is copied into external data.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, or if an ORT call fails.
    pub fn add_initializer(
        &mut self,
        name: &str,
        data_type: B::ElementType,
        shape: &[i64],
        data: &[u8],
    ) {
        assert!(!self.has_built);
        let use_external_data = data.len() >= MIN_EXTERNAL_DATA_SIZE;
        if use_external_data {
            self.add_initializer_as_external_data(name, data_type, shape, data.into());
        } else {
            self.add_initializer_as_raw_data(name, data_type, shape, data);
        }
    }

    /// `AddInitializerAsRawData`: copies the data into the graph.
    ///
    /// # Panics
    ///
    /// Panics if an ORT call fails, or if `data` is not as long as the tensor.
    fn add_initializer_as_raw_data(
        &mut self,
        name: &str,
        data_type: B::ElementType,
        shape: &[i64],
        data: &[u8],
    ) {
        let mut initializer = check_status(self.backend.create_tensor(data_type, shape));
        // `mutable_data` can be empty when there is a zero dimension in `shape`, i.e.
        // for empty tensors. WebNN does not support zero dimensions, but the ORT
        // backend may need them in some cases, e.g. when the new shape of a Reshape
        // is an empty tensor.
        let tensor = check_status(self.backend.tensor_data_mut(&mut initializer));
        // The copy checks that the sizes are equal, as `base::span::copy_from`.
        tensor.copy_from_slice(data);
        // The graph owns the initializer.
        check_status(self.backend.add_initializer_to_graph(
            graph_of(&mut self.graph),
            c_str(name),
            initializer,
            false,
        ));
    }

    /// `AddInitializerAsExternalData`: the data is kept by the external weights
    /// manager, and the graph refers to it.
    ///
    /// # Panics
    ///
    /// Panics if an ORT call fails.
    fn add_initializer_as_external_data(
        &mut self,
        name: &str,
        data_type: B::ElementType,
        shape: &[i64],
        data: Box<[u8]>,
    ) {
        let initializer = model_info_of(&mut self.model_info)
            .external_weights_manager
            .create_initializer(data, shape, data_type);
        // The graph owns the initializer.
        check_status(self.backend.add_initializer_to_graph(
            graph_of(&mut self.graph),
            c_str(name),
            initializer,
            true,
        ));
    }

    /// `CreateAttribute`: makes an attribute of a node.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, or if an ORT call fails.
    pub fn create_attribute(&self, name: &str, data: OrtOpAttrData<'_>) -> B::OpAttr {
        assert!(!self.has_built);
        // The C++ values are `base::cstring_view`s, which end at their first NUL,
        // and each C string of the list does too.
        let cut_strings: Vec<&str>;
        let data = match data {
            OrtOpAttrData::String(value) => OrtOpAttrData::String(c_str(value)),
            OrtOpAttrData::Strings(values) => {
                cut_strings = values.iter().map(|value| c_str(value)).collect();
                OrtOpAttrData::Strings(&cut_strings)
            }
            other => other,
        };
        check_status(self.backend.create_op_attr(c_str(name), &data))
    }

    /// `AddNode`: adds a node. The node takes the attributes. An empty output
    /// name, or a `None`, is an omitted optional value: it is never recorded, and
    /// it never matches an input.
    ///
    /// # Panics
    ///
    /// Panics if the model is built, or if an ORT call fails.
    pub fn add_node(
        &mut self,
        op_type: &str,
        node_name: &str,
        inputs: &[Option<&str>],
        outputs: &[Option<&str>],
        attributes: Vec<B::OpAttr>,
    ) {
        assert!(!self.has_built);
        // The inputs and outputs are given to ORT as C strings.
        let inputs: Vec<Option<&str>> = inputs.iter().map(|input| input.map(c_str)).collect();
        let outputs: Vec<Option<&str>> = outputs.iter().map(|output| output.map(c_str)).collect();
        let depends_on_graph_input = inputs.iter().any(|input| {
            input.is_some_and(|input| self.graph_input_dependent_values.contains(input))
        });
        if depends_on_graph_input {
            for output in outputs.iter().flatten() {
                if !output.is_empty() {
                    self.graph_input_dependent_values
                        .insert((*output).to_owned());
                }
            }
        }
        // The node owns the attributes.
        let node = check_status(self.backend.create_node(
            c_str(op_type),
            ORT_DEFAULT_DOMAIN,
            c_str(node_name),
            &inputs,
            &outputs,
            attributes,
        ));
        // The graph owns the node.
        check_status(
            self.backend
                .add_node_to_graph(graph_of(&mut self.graph), node),
        );
    }

    /// `DependsOnGraphInput`: whether the value `name` is a graph input, or is
    /// computed from at least one graph input. A value computed only from
    /// initializers is not. The producer of `name` must have been added.
    pub fn depends_on_graph_input(&self, name: &str) -> bool {
        self.graph_input_dependent_values.contains(name)
    }

    /// `BuildAndTakeModelInfo`: builds the model and returns it. No further method
    /// may be called on the editor afterwards.
    ///
    /// # Panics
    ///
    /// Panics if the model is already built, or if an ORT call fails.
    pub fn build_and_take_model_info(&mut self) -> Box<ModelInfo<B>> {
        assert!(!self.has_built);
        // The graph owns the inputs and the outputs.
        let inputs = std::mem::take(&mut self.inputs);
        check_status(
            self.backend
                .set_graph_inputs(graph_of(&mut self.graph), inputs),
        );
        let outputs = std::mem::take(&mut self.outputs);
        check_status(
            self.backend
                .set_graph_outputs(graph_of(&mut self.graph), outputs),
        );
        let domains: [&str; 5] = [
            ORT_DEFAULT_DOMAIN,
            MS_DOMAIN,
            MS_INTERNAL_NHWC_DOMAIN,
            MS_NCHWC_DOMAIN,
            MS_DML_DOMAIN,
        ];
        let opset_versions: [i32; 5] = [
            ORT_OPSET_VERSION,
            EP_CONTEXT_OPSET_VERSION,
            MS_INTERNAL_NHWC_DOMAIN_OPSET_VERSION,
            MS_NCHWC_DOMAIN_OPSET_VERSION,
            MS_DML_DOMAIN_OPSET_VERSION,
        ];
        let mut model = check_status(self.backend.create_model(&domains, &opset_versions));
        // The model owns the graph.
        let graph = match self.graph.take() {
            Some(graph) => graph,
            None => panic!("the graph was already given to the model"),
        };
        check_status(self.backend.add_graph_to_model(&mut model, graph));
        self.has_built = true;
        let Some(mut model_info) = self.model_info.take() else {
            panic!("the model was already built");
        };
        model_info.model = Some(model);
        model_info.operand_input_name_to_onnx_input_name = to_flat_map(std::mem::take(
            &mut self.operand_input_name_to_onnx_input_name_map,
        ));
        model_info.operand_output_name_to_onnx_output_name = to_flat_map(std::mem::take(
            &mut self.operand_output_name_to_onnx_output_name_map,
        ));
        model_info
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operand_descriptor::OperandDataType;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A tensor of the fake backend: its bytes.
    #[derive(Debug, Default)]
    struct FakeTensor {
        bytes: Vec<u8>,
    }

    /// The graph of the fake backend: a record of the calls.
    #[derive(Default)]
    struct FakeGraph {
        initializers: Vec<(String, bool, usize)>,
        nodes: Vec<String>,
        inputs: Vec<String>,
        outputs: Vec<String>,
    }

    struct FakeWeights {
        created: Rc<RefCell<usize>>,
    }

    impl ExternalWeightsManager for FakeWeights {
        type Value = FakeTensor;
        type ElementType = i32;

        fn create_initializer(
            &mut self,
            data: Box<[u8]>,
            _shape: &[i64],
            _data_type: i32,
        ) -> FakeTensor {
            *self.created.borrow_mut() += 1;
            FakeTensor {
                bytes: data.into_vec(),
            }
        }
    }

    struct FakeBackend {
        weights_created: Rc<RefCell<usize>>,
    }

    impl OrtBackend for FakeBackend {
        type ElementType = i32;
        type Value = FakeTensor;
        type ValueInfo = String;
        type Graph = FakeGraph;
        type Node = String;
        type OpAttr = String;
        type Model = Vec<String>;
        type ExternalWeights = FakeWeights;

        fn webnn_to_onnx_data_type(&self, data_type: OperandDataType) -> i32 {
            data_type as i32
        }

        fn webnn_to_onnx_shape(&self, shape: &[u32]) -> Vec<i64> {
            shape.iter().map(|&d| i64::from(d)).collect()
        }

        fn create_external_weights_manager(&self) -> FakeWeights {
            FakeWeights {
                created: self.weights_created.clone(),
            }
        }

        fn create_graph(&self) -> Result<FakeGraph, String> {
            Ok(FakeGraph::default())
        }

        fn create_value_info(
            &self,
            name: &str,
            data_type: i32,
            shape: &[i64],
        ) -> Result<String, String> {
            Ok(format!("{name}:{data_type}:{shape:?}"))
        }

        fn create_tensor(&self, _data_type: i32, shape: &[i64]) -> Result<FakeTensor, String> {
            let elements: i64 = shape.iter().product();
            // Four bytes per element, as for the float32 tensors of the tests.
            let size = usize::try_from(elements).map_err(|e| e.to_string())? * 4;
            Ok(FakeTensor {
                bytes: vec![0; size],
            })
        }

        fn tensor_data_mut<'v>(&self, value: &'v mut FakeTensor) -> Result<&'v mut [u8], String> {
            Ok(&mut value.bytes)
        }

        fn add_initializer_to_graph(
            &self,
            graph: &mut FakeGraph,
            name: &str,
            initializer: FakeTensor,
            data_is_external: bool,
        ) -> Result<(), String> {
            graph
                .initializers
                .push((name.to_owned(), data_is_external, initializer.bytes.len()));
            Ok(())
        }

        fn create_op_attr(&self, name: &str, data: &OrtOpAttrData<'_>) -> Result<String, String> {
            Ok(format!("attr:{name}:{data:?}"))
        }

        fn create_node(
            &self,
            op_type: &str,
            domain: &str,
            node_name: &str,
            inputs: &[Option<&str>],
            outputs: &[Option<&str>],
            attributes: Vec<String>,
        ) -> Result<String, String> {
            Ok(format!(
                "{domain}/{op_type}/{node_name}/{inputs:?}/{outputs:?}/{attributes:?}"
            ))
        }

        fn add_node_to_graph(&self, graph: &mut FakeGraph, node: String) -> Result<(), String> {
            graph.nodes.push(node);
            Ok(())
        }

        fn set_graph_inputs(
            &self,
            graph: &mut FakeGraph,
            inputs: Vec<String>,
        ) -> Result<(), String> {
            graph.inputs = inputs;
            Ok(())
        }

        fn set_graph_outputs(
            &self,
            graph: &mut FakeGraph,
            outputs: Vec<String>,
        ) -> Result<(), String> {
            graph.outputs = outputs;
            Ok(())
        }

        fn create_model(
            &self,
            domains: &[&str],
            opset_versions: &[i32],
        ) -> Result<Vec<String>, String> {
            Ok(domains
                .iter()
                .zip(opset_versions)
                .map(|(domain, opset)| format!("{domain}@{opset}"))
                .collect())
        }

        fn add_graph_to_model(
            &self,
            model: &mut Vec<String>,
            graph: FakeGraph,
        ) -> Result<(), String> {
            model.push(format!(
                "graph:{}:{}:{}",
                graph.inputs.len(),
                graph.outputs.len(),
                graph.nodes.len()
            ));
            Ok(())
        }
    }

    fn backend() -> FakeBackend {
        FakeBackend {
            weights_created: Rc::new(RefCell::new(0)),
        }
    }

    fn descriptor(shape: &[u32]) -> OperandDescriptor {
        OperandDescriptor::unsafe_create_for_testing(OperandDataType::Float32, shape, &[])
    }

    #[test]
    fn names_are_cut_at_the_first_nul() {
        assert_eq!(c_str("abc\0def"), "abc");
        assert_eq!(c_str("\0x"), "");
        assert_eq!(c_str("plain"), "plain");
    }

    #[test]
    fn graph_input_dependence_follows_the_nodes() {
        let mut editor = ModelEditor::new(backend());
        editor.add_input("a", &descriptor(&[2]), Some("x"));
        editor.add_node("Relu", "relu0", &[Some("a")], &[Some("b")], Vec::new());
        editor.add_node("Constant", "c0", &[None], &[Some("c")], Vec::new());
        editor.add_node(
            "Add",
            "add0",
            &[Some("b"), Some("c")],
            &[Some("d")],
            Vec::new(),
        );
        assert!(editor.depends_on_graph_input("a"));
        assert!(editor.depends_on_graph_input("b"));
        assert!(!editor.depends_on_graph_input("c"));
        assert!(editor.depends_on_graph_input("d"));
        assert!(!editor.depends_on_graph_input("missing"));
    }

    #[test]
    fn empty_output_names_are_never_recorded() {
        let mut editor = ModelEditor::new(backend());
        editor.add_input("a", &descriptor(&[2]), Some("x"));
        editor.add_node("Split", "s0", &[Some("a")], &[Some("")], Vec::new());
        assert!(!editor.depends_on_graph_input(""));
    }

    #[test]
    fn small_and_large_initializers_take_different_paths() {
        let mut editor = ModelEditor::new(backend());
        let small = WebNnConstantOperand::new(descriptor(&[4]), vec![0u8; 16].into());
        editor.add_initializer_constant("small", small);
        let large = WebNnConstantOperand::new(descriptor(&[128]), vec![0u8; 128].into());
        editor.add_initializer_constant("large", large);
        let graph = editor.graph.as_ref().map(|g| g.initializers.clone());
        assert_eq!(
            graph,
            Some(vec![
                ("small".to_owned(), false, 16),
                ("large".to_owned(), true, 128),
            ])
        );
        assert_eq!(*editor.backend.weights_created.borrow(), 1);
    }

    #[test]
    fn build_records_names_and_domains() {
        let mut editor = ModelEditor::new(backend());
        editor.add_input("a", &descriptor(&[2]), Some("x"));
        editor.add_output("b", &descriptor(&[2]), Some("y"));
        editor.add_node("Relu", "relu0", &[Some("a")], &[Some("b")], Vec::new());
        let info = editor.build_and_take_model_info();
        assert_eq!(
            info.operand_input_name_to_onnx_input_name
                .get("x")
                .map(String::as_str),
            Some("a")
        );
        assert_eq!(
            info.operand_output_name_to_onnx_output_name
                .get("y")
                .map(String::as_str),
            Some("b")
        );
        let model = info.model.clone().unwrap_or_default();
        assert_eq!(model.len(), 6);
        assert_eq!(model.first().map(String::as_str), Some("@21"));
        assert_eq!(model.last().map(String::as_str), Some("graph:1:1:1"));
    }

    #[test]
    fn duplicate_operand_names_keep_the_first() {
        let pairs = vec![
            ("x".to_owned(), "first".to_owned()),
            ("x".to_owned(), "second".to_owned()),
        ];
        assert_eq!(
            to_flat_map(pairs).get("x").map(String::as_str),
            Some("first")
        );
    }

    #[test]
    fn attributes_are_created_with_their_name() {
        let editor = ModelEditor::new(backend());
        assert_eq!(
            editor.create_attribute("axis", OrtOpAttrData::Int(1)),
            "attr:axis:Int(1)"
        );
    }

    #[test]
    fn attribute_names_and_strings_are_cut_at_the_first_nul() {
        let editor = ModelEditor::new(backend());
        assert_eq!(
            editor.create_attribute("ax\0is", OrtOpAttrData::String("a\0b")),
            "attr:ax:String(\"a\")"
        );
        assert_eq!(
            editor.create_attribute("s", OrtOpAttrData::Strings(&["x\0y", "z"])),
            "attr:s:Strings([\"x\", \"z\"])"
        );
    }
}
