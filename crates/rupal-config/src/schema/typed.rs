//! Typed config: a config object with its resolved schema
//! (`TypedConfigManager::createFromNameAndData()`, `Mapping`, `Sequence`).
//!
//! The tree is built eagerly in an arena: each node knows its parent, so that
//! `%parent` expressions and `getStaticTypeRoot()` work like in PHP.

use rupal_php_compat::{PhpArray, Value};

use super::registry::{SchemaRegistry, add_default, type_string};
use super::resolve::{ResolveContext, resolve_dynamic_type_name};
use super::{SchemaError, key_str};

/// The index of a node in a [`TypedConfig`].
pub type NodeId = usize;

/// The PHP class of a typed config element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementClass {
    /// `Drupal\Core\Config\Schema\Mapping`
    Mapping,
    /// `Drupal\Core\Config\Schema\Sequence`
    Sequence,
    /// `Drupal\Core\Config\Schema\Undefined`
    Undefined,
    /// `Drupal\Core\Config\Schema\Ignore`
    Ignore,
    /// `BooleanData`
    Boolean,
    /// `IntegerData`
    Integer,
    /// `Timestamp` (an integer and a date)
    Timestamp,
    /// `FloatData`
    Float,
    /// `StringData`
    String,
    /// `Uri` (a string with a scheme)
    Uri,
    /// `Email` (a string)
    Email,
    /// `Enum`
    Enum,
    /// Any other class.
    Other(String),
}

impl ElementClass {
    /// Maps a PHP class name.
    pub fn from_class(class: &str) -> Self {
        let class = class.trim_start_matches('\\');
        match class {
            "Drupal\\Core\\Config\\Schema\\Mapping" => Self::Mapping,
            "Drupal\\Core\\Config\\Schema\\Sequence" => Self::Sequence,
            "Drupal\\Core\\Config\\Schema\\Undefined" => Self::Undefined,
            "Drupal\\Core\\Config\\Schema\\Ignore" => Self::Ignore,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\BooleanData" => Self::Boolean,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\IntegerData" => Self::Integer,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\Timestamp" => Self::Timestamp,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\FloatData" => Self::Float,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\StringData" => Self::String,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\Uri" => Self::Uri,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\Email" => Self::Email,
            "Drupal\\Core\\TypedData\\Plugin\\DataType\\Enum" => Self::Enum,
            other => Self::Other(other.to_string()),
        }
    }

    /// `ArrayElement` (mapping or sequence).
    pub fn is_array_element(&self) -> bool {
        matches!(self, Self::Mapping | Self::Sequence)
    }

    /// Implements `PrimitiveInterface`.
    pub fn is_primitive(&self) -> bool {
        matches!(
            self,
            Self::Boolean
                | Self::Integer
                | Self::Timestamp
                | Self::Float
                | Self::String
                | Self::Uri
                | Self::Email
        )
    }
}

/// One element of a typed config object.
#[derive(Debug, Clone)]
pub struct Node {
    /// The key in the parent (the config name for the root).
    pub name: Option<String>,
    /// The parent element.
    pub parent: Option<NodeId>,
    /// The data definition (`DataDefinition::toArray()`).
    pub definition: PhpArray,
    /// The value (NULL when not set).
    pub value: Value,
    /// The class of the element.
    pub class: ElementClass,
    /// The child elements (for mappings and sequences), in value key order.
    pub children: Vec<NodeId>,
}

impl Node {
    /// `DataDefinition::getDataType()`.
    pub fn data_type(&self) -> &str {
        match self.definition.get("type").and_then(Value::as_str) {
            Some(t) if !t.is_empty() && t != "0" => t,
            _ => "any",
        }
    }

    /// `DataDefinition::isRequired()`.
    pub fn is_required(&self) -> bool {
        self.definition
            .get("required")
            .is_some_and(rupal_component::nested_array::php_truthy)
    }
}

/// A typed config object.
#[derive(Debug, Clone)]
pub struct TypedConfig {
    nodes: Vec<Node>,
}

impl TypedConfig {
    /// `TypedConfigManager::createFromNameAndData()`.
    pub fn create_from_name_and_data(
        registry: &SchemaRegistry,
        name: &str,
        data: &Value,
    ) -> Result<Self, SchemaError> {
        let mut tree = Self { nodes: Vec::new() };
        let definition = registry.get_definition(name)?;
        let data_definition = tree.build_data_definition(registry, definition, data, None, None)?;
        tree.create(
            registry,
            data_definition,
            data.clone(),
            Some(name.to_string()),
            None,
        )?;
        Ok(tree)
    }

    /// The root element.
    pub fn root(&self) -> NodeId {
        0
    }

    /// A node.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// The number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree has no nodes (never true for a built tree).
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The property path of a node relative to the root (`a.b.c`; the root is
    /// the empty path). This is the path of validation violations.
    pub fn relative_path(&self, id: NodeId) -> String {
        let mut parts = Vec::new();
        let mut cur = id;
        while let Some(parent) = self.nodes[cur].parent {
            parts.push(self.nodes[cur].name.clone().unwrap_or_default());
            cur = parent;
        }
        parts.reverse();
        parts.join(".")
    }

    /// `TypedData::getPropertyPath()`: the path with the root name.
    pub fn property_path(&self, id: NodeId) -> String {
        let rel = self.relative_path(id);
        let root = self.nodes[0].name.clone().unwrap_or_default();
        if rel.is_empty() {
            root
        } else {
            format!("{root}.{rel}")
        }
    }

    /// The resolved type of each element, in pre-order: (relative key path,
    /// data type).
    pub fn types(&self) -> Vec<(Vec<String>, String)> {
        let mut out = Vec::new();
        self.collect_types(0, &mut Vec::new(), &mut out);
        out
    }

    fn collect_types(
        &self,
        id: NodeId,
        path: &mut Vec<String>,
        out: &mut Vec<(Vec<String>, String)>,
    ) {
        let node = &self.nodes[id];
        out.push((path.clone(), node.data_type().to_string()));
        for child in &node.children {
            path.push(self.nodes[*child].name.clone().unwrap_or_default());
            self.collect_types(*child, path, out);
            path.pop();
        }
    }

    /// Finds an element by a dotted path relative to the root
    /// (`ArrayElement::get()`).
    pub fn get(&self, path: &str) -> Option<NodeId> {
        let mut cur = 0;
        for part in path.split('.') {
            cur = *self.nodes[cur]
                .children
                .iter()
                .find(|c| self.nodes[**c].name.as_deref() == Some(part))?;
        }
        Some(cur)
    }

    /// `TypedDataManager::create()` + `ArrayElement::parse()`.
    fn create(
        &mut self,
        registry: &SchemaRegistry,
        mut definition: PhpArray,
        value: Value,
        name: Option<String>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, SchemaError> {
        let class = definition
            .get("class")
            .and_then(Value::as_str)
            .map(ElementClass::from_class)
            .unwrap_or(ElementClass::Other(String::new()));
        if class == ElementClass::Mapping {
            process_mapping_definition(
                &mut definition,
                name.as_deref(),
                parent.map(|p| self.property_path(p)),
            )?;
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            name,
            parent,
            definition,
            value,
            class,
            children: Vec::new(),
        });
        if self.nodes[id].class.is_array_element() {
            let keys: Vec<(String, Value)> = match &self.nodes[id].value {
                Value::Array(a) => a.iter().map(|(k, v)| (key_str(k), v.clone())).collect(),
                _ => Vec::new(),
            };
            let mut children = Vec::with_capacity(keys.len());
            for (key, child_value) in keys {
                let element_definition = self.element_definition(id, &key);
                let data_definition = self.build_data_definition(
                    registry,
                    element_definition,
                    &child_value,
                    Some(&key),
                    Some(id),
                )?;
                let child =
                    self.create(registry, data_definition, child_value, Some(key), Some(id))?;
                children.push(child);
            }
            self.nodes[id].children = children;
        }
        Ok(id)
    }

    /// `Mapping::getElementDefinition()` / `Sequence::getElementDefinition()`
    /// (before `buildDataDefinition()`).
    fn element_definition(&self, id: NodeId, key: &str) -> PhpArray {
        let node = &self.nodes[id];
        let found = match node.class {
            ElementClass::Mapping => node
                .definition
                .get("mapping")
                .and_then(|m| m.as_array())
                .and_then(|m| m.get(super::registry::php_key(key))),
            _ => node
                .definition
                .get("sequence")
                .filter(|s| rupal_component::nested_array::php_truthy(s)),
        };
        found.and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// `TypedConfigManager::buildDataDefinition()`.
    fn build_data_definition(
        &self,
        registry: &SchemaRegistry,
        mut definition: PhpArray,
        value: &Value,
        name: Option<&str>,
        parent: Option<NodeId>,
    ) -> Result<PhpArray, SchemaError> {
        add_default(&mut definition, "type", Value::str("undefined"));
        let mut type_name = definition
            .get("type")
            .and_then(type_string)
            .unwrap_or_default();
        let mut resolved_with: Option<ResolveContext<'_>> = None;
        if type_name.find(']').is_some_and(|p| p > 0) {
            let ctx = ResolveContext {
                tree: self,
                value: value.as_array(),
                parent,
                key: name,
                type_name: None,
            };
            type_name = resolve_dynamic_type_name(&type_name, &ctx)?;
            definition.remove("type");
            resolved_with = Some(ctx);
        }
        let type_definition =
            registry.get_definition_with_replacements(&type_name, resolved_with.as_ref())?;
        for (k, v) in type_definition.iter() {
            if !definition.contains_key(k.clone()) {
                definition.insert(k.clone(), v.clone());
            }
        }
        // createDataDefinition($type): ['type' => $type] first, then the
        // other keys that are not set.
        let mut data_definition = PhpArray::new();
        if let Some(t) = definition.get("type") {
            data_definition.insert("type", t.clone());
        }
        for (k, v) in definition.iter() {
            let set = data_definition
                .get(k.clone())
                .is_some_and(|x| !matches!(x, Value::Null));
            if !set {
                data_definition.insert(k.clone(), v.clone());
            }
        }
        if let Some(parent) = parent
            && self.root_has_opted_in(registry, parent)?
        {
            let required = match data_definition.get("nullable") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(false)) => true,
                Some(_) => false,
            };
            data_definition.insert("required", Value::Bool(required));
        }
        Ok(data_definition)
    }

    /// Whether the root has the `FullyValidatable` constraint
    /// (`$typed_config->getConstraints()` of `ConfigActionManager` and
    /// `RecipeConfigInstaller`).
    ///
    /// # Errors
    ///
    /// A schema type that does not resolve.
    pub fn is_fully_validatable(&self, registry: &SchemaRegistry) -> Result<bool, SchemaError> {
        self.has_fully_validatable(registry, 0)
    }

    /// Whether the root (or the static type root of `object`) has the
    /// `FullyValidatable` constraint.
    pub(crate) fn root_has_opted_in(
        &self,
        registry: &SchemaRegistry,
        object: NodeId,
    ) -> Result<bool, SchemaError> {
        let root_type = self.nodes[0].data_type().to_string();
        let static_root = self.static_type_root(object);
        let static_type = self.nodes[static_root].data_type().to_string();
        if root_type != static_type {
            return self.has_fully_validatable(registry, static_root);
        }
        self.has_fully_validatable(registry, 0)
    }

    /// The opt-in check of `ValidKeysConstraintValidator`: the root must have
    /// `FullyValidatable`, and the static type root too when it differs.
    /// (`buildDataDefinition()` only checks the static type root then.)
    pub(crate) fn root_and_static_root_opted_in(
        &self,
        registry: &SchemaRegistry,
        object: NodeId,
    ) -> Result<bool, SchemaError> {
        if !self.has_fully_validatable(registry, 0)? {
            return Ok(false);
        }
        let static_root = self.static_type_root(object);
        if self.nodes[0].data_type() != self.nodes[static_root].data_type() {
            return self.has_fully_validatable(registry, static_root);
        }
        Ok(true)
    }

    fn has_fully_validatable(
        &self,
        registry: &SchemaRegistry,
        id: NodeId,
    ) -> Result<bool, SchemaError> {
        Ok(
            super::validate::constraint_names(registry, &self.nodes[id])?
                .iter()
                .any(|n| n == "FullyValidatable"),
        )
    }

    /// The unresolved type of a node as its parent defines it (the `type` of
    /// the parent's `mapping` entry or `sequence`).
    pub fn original_type(&self, id: NodeId) -> Option<String> {
        let node = &self.nodes[id];
        let parent = &self.nodes[node.parent?];
        let def = match parent.class {
            ElementClass::Mapping => parent
                .definition
                .get("mapping")?
                .as_array()?
                .get(super::registry::php_key(node.name.as_deref()?))?,
            _ => parent.definition.get("sequence")?,
        };
        def.get("type").and_then(type_string)
    }

    /// `TypedConfigManager::getStaticTypeRoot()`.
    pub fn static_type_root(&self, object: NodeId) -> NodeId {
        let mut cur = object;
        while cur != 0 {
            if self.original_type(cur).is_some_and(|t| t.contains(']')) {
                return cur;
            }
            match self.nodes[cur].parent {
                Some(p) => cur = p,
                None => break,
            }
        }
        0
    }
}

/// The `Mapping` constructor: each mapping entry must be an array; entries
/// get `requiredKey` (`processRequiredKeyFlags()`).
fn process_mapping_definition(
    definition: &mut PhpArray,
    name: Option<&str>,
    parent_path: Option<String>,
) -> Result<(), SchemaError> {
    let Some(Value::Array(mapping)) = definition.get_mut("mapping") else {
        return Ok(());
    };
    for (key, entry) in mapping.iter_mut() {
        let Value::Array(entry) = entry else {
            let key = key_str(key);
            let name = name.unwrap_or_default();
            let at = match &parent_path {
                Some(p) => format!("{p}:{name}"),
                None => name.to_string(),
            };
            return Err(SchemaError::Logic(format!(
                "The mapping definition at `{at}` is invalid: its `{key}` key contains a non-array value. It must be an array."
            )));
        };
        match entry.get("requiredKey") {
            Some(Value::Bool(false)) => {}
            Some(_) => {
                return Err(SchemaError::Logic(
                    "The `requiredKey` flag must either be omitted or have `false` as the value."
                        .to_string(),
                ));
            }
            None => {
                let required = !entry.contains_key("deprecated");
                entry.insert("requiredKey", Value::Bool(required));
            }
        }
    }
    Ok(())
}
