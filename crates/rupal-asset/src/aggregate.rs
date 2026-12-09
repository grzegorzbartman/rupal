//! CSS/JS aggregation: `CssCollectionGrouper`,
//! `JsCollectionGrouper`, `CssCollectionOptimizerLazy`,
//! `JsCollectionOptimizerLazy` (aggregate URLs), `AssetGroupSetHashTrait`
//! (file names), `optimizeGroup()` (aggregate bodies) and the controller
//! logic of `AssetControllerBase::deliver()` (`system.css_asset`,
//! `system.js_asset`).
//!
//! Groups keep the PHP array shape: the file name is an HMAC of the PHP
//! `serialize()` of the group, so every key and its order matter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rupal_component::nested_array::php_truthy;
use rupal_component::url_helper::{build_query, compress_query_parameter};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::error::AssetError;
use crate::resolver::{AssetResolver, AttachedAssets, CssAsset, JsAsset, JsAssets, JsItem};

/// What aggregate URLs depend on besides the assets.
#[derive(Debug, Clone)]
pub struct AggregateContext {
    /// The Drupal root: the asset paths are relative to it (file contents
    /// go into the file name hash and into the aggregate).
    pub docroot: PathBuf,
    /// `Settings::getHashSalt()`.
    pub hash_salt: Vec<u8>,
    /// The active theme (`theme` query argument).
    pub theme: String,
    /// The current language (`language` query argument).
    pub language: String,
    /// The URL of `assets://` without a trailing slash
    /// (`/sites/default/files`).
    pub assets_url: String,
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(php_truthy)
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_component::php::to_php_string)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

fn target(item: &PhpArray, kind: &str) -> Value {
    item.get("aggregate_target")
        .and_then(Value::as_array)
        .and_then(|a| a.get(kind))
        .cloned()
        .unwrap_or(Value::Null)
}

fn push_to(group: &mut PhpArray, key: &str, v: Value) {
    let slot = group.entry(key);
    if !matches!(slot, Value::Array(_)) {
        *slot = Value::Array(PhpArray::new());
    }
    if let Value::Array(a) = slot {
        a.push(v);
    }
}

/// `CssCollectionGrouper::group()`.
pub fn group_css(css_assets: &[CssAsset]) -> Vec<PhpArray> {
    let mut groups: Vec<PhpArray> = Vec::new();
    let mut current: Option<Vec<Value>> = None;
    let mut first_seen: HashMap<(String, String), usize> = HashMap::new();
    let mut record_libraries = true;
    for asset in css_assets {
        let item = &asset.options;
        let kind = text(item.get("type"));
        let media_print = item.get("media").and_then(Value::as_str) == Some("print");
        let css_target = target(item, "css");
        let group_keys: Option<Vec<Value>> = match kind.as_str() {
            "file" => {
                let mut keys = truthy(item.get("preprocess"))
                    .then(|| vec![Value::str("file"), Value::Bool(media_print)]);
                if php_truthy(&css_target) {
                    // `$group_keys[] = ...` on FALSE makes an array.
                    let k = keys.get_or_insert_with(Vec::new);
                    if css_target == Value::Bool(true) {
                        k.push(item.get("library").cloned().unwrap_or(Value::Null));
                    } else {
                        k.push(css_target.clone());
                    }
                    k.push(item.get("category").cloned().unwrap_or(Value::Null));
                }
                keys
            }
            _ => None,
        };
        let new_group = match (&group_keys, &current) {
            (Some(g), Some(c)) => g != c,
            _ => true,
        };
        if new_group {
            record_libraries = true;
            let mut g = item.clone();
            if !media_print {
                g.insert("media", Value::str("all"));
            }
            for k in ["data", "weight", "basename", "library", "group"] {
                g.remove(k);
            }
            g.insert("items", Value::Array(PhpArray::new()));
            groups.push(g);
            current = group_keys.filter(|k| !k.is_empty());
        }
        let i = groups.len() - 1;
        if php_truthy(&css_target) {
            let library = item.get("library").cloned().unwrap_or(Value::Null);
            if record_libraries {
                push_to(&mut groups[i], "libraries", library.clone());
            }
            let key = (text(Some(&library)), text(item.get("category")));
            let seen = *first_seen.entry(key).or_insert(i);
            if seen != i {
                for g in [seen, i] {
                    groups[g].remove("libraries");
                    groups[g].remove("category");
                }
                record_libraries = false;
            }
        }
        push_to(&mut groups[i], "items", Value::Array(item.clone()));
    }
    groups
}

/// `JsCollectionGrouper::group()` (file items only: the settings item is
/// not grouped).
pub fn group_js(js_assets: &[&PhpArray]) -> Vec<PhpArray> {
    let mut groups: Vec<PhpArray> = Vec::new();
    let mut current: Option<Vec<Value>> = None;
    let mut first_seen: HashMap<String, usize> = HashMap::new();
    let mut record_libraries = true;
    for item in js_assets {
        let kind = text(item.get("type"));
        let js_target = target(item, "js");
        let group_keys: Option<Vec<Value>> = match kind.as_str() {
            "file" => {
                let mut keys = truthy(item.get("preprocess")).then(|| {
                    vec![
                        Value::str("file"),
                        item.get("group").cloned().unwrap_or(Value::Null),
                    ]
                });
                if js_target == Value::Bool(true) {
                    keys.get_or_insert_with(Vec::new)
                        .push(item.get("library").cloned().unwrap_or(Value::Null));
                } else if php_truthy(&js_target) {
                    keys.get_or_insert_with(Vec::new).push(js_target.clone());
                }
                keys
            }
            _ => None,
        };
        let new_group = match (&group_keys, &current) {
            (Some(g), Some(c)) => g != c,
            _ => true,
        };
        if new_group {
            record_libraries = true;
            let mut g = (*item).clone();
            for k in ["data", "weight", "library"] {
                g.remove(k);
            }
            g.insert("items", Value::Array(PhpArray::new()));
            groups.push(g);
            current = group_keys.filter(|k| !k.is_empty());
        }
        let index = groups.len() - 1;
        let library = text(item.get("library"));
        match first_seen.get(&library) {
            None => {
                first_seen.insert(library.clone(), index);
                if record_libraries {
                    push_to(&mut groups[index], "libraries", Value::str(&library));
                }
            }
            Some(&seen) if seen != index => {
                groups[seen].remove("libraries");
                groups[index].remove("libraries");
                record_libraries = false;
            }
            Some(_) => {}
        }
        push_to(&mut groups[index], "items", Value::Array((*item).clone()));
    }
    for g in &mut groups {
        if let Some(Value::Array(libs)) = g.get("libraries") {
            let mut unique: Vec<Value> = Vec::new();
            for (_, v) in libs.iter() {
                if !unique.contains(v) {
                    unique.push(v.clone());
                }
            }
            let mut list = PhpArray::new();
            for v in unique {
                list.push(v);
            }
            g.insert("libraries", Value::Array(list));
        }
    }
    groups
}

/// `hash_file('xxh64', $path)`: 16 lowercase hex digits.
fn xxh64_file(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(format!("{:016x}", xxhash_rust::xxh64::xxh64(&bytes, 0)))
}

/// `AssetGroupSetHashTrait::generateHash()`.
pub fn generate_hash(group: &PhpArray, docroot: &Path, hash_salt: &[u8]) -> String {
    const GROUP_KEYS: [&str; 4] = ["type", "group", "media", "browsers"];
    let mut asset_group = PhpArray::new();
    for (k, v) in group.iter() {
        if matches!(k, ArrayKey::Str(s) if GROUP_KEYS.iter().any(|g| g.as_bytes() == s.as_slice()))
        {
            asset_group.insert(k.clone(), v.clone());
        }
    }
    let mut items = PhpArray::new();
    if let Some(Value::Array(list)) = group.get("items") {
        for (key, asset) in list.iter() {
            let Value::Array(asset) = asset else { continue };
            let mut normalized = asset.clone();
            for k in GROUP_KEYS.iter().chain(&["weight"]) {
                normalized.remove(*k);
            }
            let data = text(asset.get("data"));
            let path = docroot.join(&data);
            let version = if path.exists() {
                xxh64_file(&path).map(|h| Value::str(&h))
            } else {
                None
            };
            let version =
                version.unwrap_or_else(|| asset.get("version").cloned().unwrap_or(Value::Null));
            normalized.insert("version", version);
            items.insert(key.clone(), Value::Array(normalized));
        }
    }
    asset_group.insert("items", Value::Array(items));
    let mut normalized = PhpArray::new();
    normalized.insert("asset_group", Value::Array(asset_group));
    let serialized = rupal_php_compat::serialize(&Value::Array(normalized));
    rupal_component::crypt::hmac_base64(&serialized, hash_salt)
}

fn join_libraries(v: Option<&Value>) -> String {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|(_, v)| text(Some(v)))
            .collect::<Vec<_>>()
            .join(","),
        _ => String::new(),
    }
}

fn compress(s: &str) -> Value {
    Value::str(&compress_query_parameter(s.as_bytes()))
}

impl AssetResolver<'_> {
    /// The query arguments of the aggregate URLs of `kind` (`css`, `js`)
    /// for the libraries to load: the first request's arguments for this
    /// set ([`LibraryDiscovery::aggregate_query_args`](crate::LibraryDiscovery::aggregate_query_args)).
    fn query_args(
        &self,
        kind: &str,
        libraries: &[String],
        assets: &AttachedAssets,
        ctx: &AggregateContext,
    ) -> Result<PhpArray, AssetError> {
        let key = format!(
            "{kind}:{}:{}:{}",
            ctx.theme,
            ctx.language,
            libraries.join(",")
        );
        self.discovery()
            .aggregate_query_args(&key, || self.compute_query_args(libraries, assets, ctx))
    }

    fn compute_query_args(
        &self,
        libraries: &[String],
        assets: &AttachedAssets,
        ctx: &AggregateContext,
    ) -> Result<PhpArray, AssetError> {
        let mut args = PhpArray::new();
        args.insert("language", Value::str(&ctx.language));
        args.insert("theme", Value::str(&ctx.theme));
        let include = self.minimal_representative_subset(libraries)?.join(",");
        args.insert("include", compress(&include));
        if !assets.already_loaded.is_empty() {
            let exclude = self
                .minimal_representative_subset(&assets.already_loaded)?
                .join(",");
            args.insert("exclude", compress(&exclude));
        }
        Ok(args)
    }

    /// `getCssAssets($assets, TRUE)`: the CSS groups, aggregated ones with
    /// their aggregate URL (`preprocessed` set) in `data`.
    ///
    /// # Errors
    ///
    /// [`AssetError`] of the resolver.
    pub fn css_assets_optimized(
        &self,
        assets: &AttachedAssets,
        ctx: &AggregateContext,
    ) -> Result<Vec<CssAsset>, AssetError> {
        let css = self.css_assets(assets)?;
        if css.is_empty() {
            return Ok(Vec::new());
        }
        let libraries = self.libraries_to_load(assets, Some("css"))?;
        let groups = group_css(&css);
        let mut out: Vec<PhpArray> = Vec::with_capacity(groups.len());
        for group in &groups {
            let mut asset = group.clone();
            let first_data = || {
                group
                    .get("items")
                    .and_then(Value::as_array)
                    .and_then(|i| i.iter().next())
                    .and_then(|(_, v)| v.as_array())
                    .and_then(|i| i.get("data"))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            match text(group.get("type")).as_str() {
                "file" if !truthy(group.get("preprocess")) => asset.insert("data", first_data()),
                "file" => {
                    asset.insert("preprocessed", Value::Bool(true));
                }
                "external" => asset.insert("data", first_data()),
                _ => {}
            }
            out.push(asset);
        }
        let query_args = self.query_args("css", &libraries, assets, ctx)?;
        for (order, asset) in out.iter_mut().enumerate() {
            if truthy(asset.get("preprocessed")) {
                let mut query = PhpArray::new();
                query.insert("delta", Value::str(&order.to_string()));
                for (k, v) in query_args.iter() {
                    query.insert(k.clone(), v.clone());
                }
                if asset.contains_key("libraries") {
                    for k in ["include", "exclude", "delta"] {
                        query.remove(k);
                    }
                    query.insert(
                        "libraries",
                        compress(&join_libraries(asset.get("libraries"))),
                    );
                    query.insert(
                        "category",
                        asset.get("category").cloned().unwrap_or(Value::Null),
                    );
                }
                let hash = generate_hash(asset, &ctx.docroot, &ctx.hash_salt);
                asset.insert(
                    "data",
                    Value::str(&format!(
                        "{}/css/css_{hash}.css?{}",
                        ctx.assets_url,
                        build_query(&query)
                    )),
                );
            }
            asset.remove("items");
        }
        Ok(out.into_iter().map(CssAsset::from_options).collect())
    }

    /// `getJsAssets($assets, TRUE)`: the header and footer JS with the
    /// groups of each list aggregated (`JsCollectionOptimizerLazy`).
    ///
    /// # Errors
    ///
    /// [`AssetError`] of the resolver.
    pub fn js_assets_optimized(
        &self,
        assets: &AttachedAssets,
        ctx: &AggregateContext,
    ) -> Result<JsAssets, AssetError> {
        let js = self.js_assets(assets)?;
        let libraries = self.libraries_to_load(assets, Some("js"))?;
        let header = self.optimize_js_list(js.header, &libraries, assets, ctx)?;
        let footer = self.optimize_js_list(js.footer, &libraries, assets, ctx)?;
        Ok(JsAssets { header, footer })
    }

    fn optimize_js_list(
        &self,
        list: Vec<JsItem>,
        libraries: &[String],
        assets: &AttachedAssets,
        ctx: &AggregateContext,
    ) -> Result<Vec<JsItem>, AssetError> {
        let mut settings = None;
        let mut files: Vec<JsAsset> = Vec::new();
        for item in list {
            match item {
                JsItem::Settings(s) => settings = Some(s),
                JsItem::File(f) => files.push(f),
            }
        }
        let options: Vec<&PhpArray> = files.iter().map(|f| &f.options).collect();
        let groups = group_js(&options);
        let mut out: Vec<PhpArray> = Vec::with_capacity(groups.len());
        for group in &groups {
            let mut asset = group.clone();
            let first_data = || {
                group
                    .get("items")
                    .and_then(Value::as_array)
                    .and_then(|i| i.iter().next())
                    .and_then(|(_, v)| v.as_array())
                    .and_then(|i| i.get("data"))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            match text(group.get("type")).as_str() {
                "file" if !truthy(group.get("preprocess")) => asset.insert("data", first_data()),
                "file" => asset.insert("preprocessed", Value::Bool(true)),
                "external" => asset.insert("data", first_data()),
                _ => {}
            }
            out.push(asset);
        }
        if !libraries.is_empty() {
            let query_args = self.query_args("js", libraries, assets, ctx)?;
            for (order, asset) in out.iter_mut().enumerate() {
                if truthy(asset.get("preprocessed")) {
                    let mut query = PhpArray::new();
                    let scope = if asset.get("scope").and_then(Value::as_str) == Some("header") {
                        "header"
                    } else {
                        "footer"
                    };
                    query.insert("scope", Value::str(scope));
                    query.insert("delta", Value::str(&order.to_string()));
                    for (k, v) in query_args.iter() {
                        query.insert(k.clone(), v.clone());
                    }
                    if asset.contains_key("libraries") {
                        for k in ["include", "exclude", "delta", "scope"] {
                            query.remove(k);
                        }
                        if let Some(Value::Array(items)) = asset.get_mut("items") {
                            for (_, item) in items.iter_mut() {
                                if let Value::Array(item) = item {
                                    item.remove("scope");
                                }
                            }
                        }
                        query.insert(
                            "libraries",
                            compress(&join_libraries(asset.get("libraries"))),
                        );
                    }
                    let hash = generate_hash(asset, &ctx.docroot, &ctx.hash_salt);
                    asset.insert(
                        "data",
                        Value::str(&format!(
                            "{}/js/js_{hash}.js?{}",
                            ctx.assets_url,
                            build_query(&query)
                        )),
                    );
                }
                asset.remove("items");
            }
        }
        let mut items: Vec<JsItem> = Vec::with_capacity(out.len() + 1);
        if let Some(s) = settings {
            items.push(JsItem::Settings(s));
        }
        items.extend(
            out.into_iter()
                .map(|o| JsItem::File(JsAsset::from_options(o))),
        );
        Ok(items)
    }
}

/// `CssCollectionOptimizerLazy::optimizeGroup()`: the aggregate file.
pub fn optimize_css_group(group: &PhpArray, docroot: &Path) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    let mut current_license: Option<Value> = None;
    if let Some(Value::Array(items)) = group.get("items") {
        for (_, asset) in items.iter() {
            let Value::Array(asset) = asset else { continue };
            let license = asset.get("license").cloned().unwrap_or(Value::Null);
            if current_license.as_ref() != Some(&license) {
                data.extend_from_slice(&license_comment(&license));
            }
            current_license = Some(license);
            let minified = truthy(asset.get("minified"));
            let external = asset.get("type").and_then(Value::as_str) == Some("external");
            if minified && external {
                // file_get_contents() of a URL: not fetched by Rupal.
                continue;
            }
            data.extend_from_slice(&crate::css_optimizer::optimize(asset, docroot));
        }
    }
    crate::css_optimizer::hoist_imports(&data)
}

fn license_comment(license: &Value) -> Vec<u8> {
    let l = license.as_array();
    let name = text(l.and_then(|l| l.get("name")));
    let url = text(l.and_then(|l| l.get("url")));
    format!("/* @license {name} {url} */\n").into_bytes()
}

/// `JsCollectionOptimizerLazy::optimizeGroup()`: the aggregate file.
pub fn optimize_js_group(group: &PhpArray, docroot: &Path) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    let mut current_license: Option<Value> = None;
    if let Some(Value::Array(items)) = group.get("items") {
        for (_, asset) in items.iter() {
            let Value::Array(asset) = asset else { continue };
            let license = asset.get("license").cloned().unwrap_or(Value::Null);
            if current_license.as_ref() != Some(&license) {
                data.extend_from_slice(&license_comment(&license));
            }
            current_license = Some(license);
            let path = docroot.join(text(asset.get("data")));
            if truthy(asset.get("minified")) {
                data.extend_from_slice(&std::fs::read(&path).unwrap_or_default());
            } else {
                data.extend_from_slice(&crate::js_optimizer::optimize(asset, &path));
            }
            data.extend_from_slice(b";\n");
        }
    }
    crate::js_optimizer::clean(&data)
}

/// The kind of an aggregate (`system.css_asset` or `system.js_asset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregateKind {
    /// `css`.
    Css,
    /// `js`.
    Js,
}

impl AggregateKind {
    /// `css` or `js`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Css => "css",
            Self::Js => "js",
        }
    }

    /// The `Content-Type` of the controller response.
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Css => "text/css; charset=UTF-8",
            Self::Js => "text/javascript; charset=UTF-8",
        }
    }
}

/// The answer of [`AssetResolver::deliver_aggregate`].
#[derive(Debug, Clone, PartialEq)]
pub enum Delivery {
    /// 200 with the aggregate.
    Aggregate(Vec<u8>),
    /// 301 to the same URL with this file name (the hash did not match).
    Redirect(String),
    /// 400 (`BadRequestHttpException`) with its message.
    BadRequest(String),
}

impl AssetResolver<'_> {
    /// `AssetControllerBase::deliver()` without the file system: the
    /// aggregate for `file_name` and the query arguments of the request.
    /// The caller checks that the `theme` argument is the theme of this
    /// resolver's discovery.
    ///
    /// # Errors
    ///
    /// [`AssetError`] of the resolver.
    pub fn deliver_aggregate(
        &self,
        kind: AggregateKind,
        file_name: &str,
        query: &PhpArray,
        ctx: &AggregateContext,
    ) -> Result<Delivery, AssetError> {
        let bad = |m: &str| Ok(Delivery::BadRequest(m.to_owned()));
        let has = |k: &str| query.contains_key(k);
        if kind == AggregateKind::Css {
            if has("libraries") && !has("category") {
                return bad("Category must be passed when libraries are passed.");
            }
            if has("category") && !has("libraries") {
                return bad("Libraries must be passed when category is passed.");
            }
        }
        if !has("theme") {
            return bad("The theme must be passed as a query argument");
        }
        if !has("libraries") {
            let numeric = query
                .get("delta")
                .is_some_and(|d| is_numeric(&text(Some(d))));
            if !numeric {
                return bad("The numeric delta must be passed as a query argument");
            }
            if !has("include") {
                return bad("The libraries to include must be passed as a query argument");
            }
        }
        if !has("language") {
            return bad("The language must be passed as a query argument");
        }
        let ext = kind.as_str();
        let base = file_name
            .strip_suffix(&format!(".{ext}"))
            .unwrap_or(file_name);
        let (prefix, received_hash) = match base.split_once('_') {
            Some((p, h)) => (p, Some(h)),
            None => (base, None),
        };
        if prefix != ext {
            return bad("The filename prefix must match the file extension");
        }
        let Some(received_hash) = received_hash else {
            return bad("Invalid filename");
        };
        let list = |k: &str| -> Vec<String> {
            let raw = rupal_component::url_helper::uncompress_query_parameter(&text(query.get(k)));
            String::from_utf8_lossy(&raw)
                .split(',')
                .map(str::to_owned)
                .collect()
        };
        let include = if has("include") {
            list("include")
        } else {
            list("libraries")
        };
        let exclude = if has("exclude") {
            list("exclude")
        } else {
            Vec::new()
        };
        for library in include.iter().chain(&exclude) {
            if !library.contains('/') {
                return bad(&format!(
                    "The \"{library}\" library name must include at least one slash."
                ));
            }
        }
        let attached = AttachedAssets {
            libraries: include,
            already_loaded: exclude,
            settings: PhpArray::new(),
        };
        let with_dependencies = !has("libraries");
        let groups = match kind {
            AggregateKind::Css => {
                let mut css = self.css_assets_with(&attached, with_dependencies)?;
                if has("category") {
                    let category = text(query.get("category"));
                    css.retain(|a| {
                        a.options.get("category").and_then(Value::as_str) == Some(category.as_str())
                    });
                }
                group_css(&css)
            }
            AggregateKind::Js => {
                let js = self.js_assets_with(&attached, with_dependencies)?;
                let mut items: Vec<PhpArray> = Vec::new();
                let files = |list: Vec<JsItem>| {
                    list.into_iter().filter_map(|i| match i {
                        JsItem::File(f) => Some(f.options),
                        JsItem::Settings(_) => None,
                    })
                };
                if has("libraries") {
                    for mut o in files(js.header).chain(files(js.footer)) {
                        o.remove("scope");
                        items.push(o);
                    }
                } else {
                    let Some(scope) = query.get("scope") else {
                        return bad("The URL must have a scope query argument.");
                    };
                    let list = if text(Some(scope)) == "header" {
                        js.header
                    } else {
                        js.footer
                    };
                    items.extend(files(list));
                }
                let refs: Vec<&PhpArray> = items.iter().collect();
                group_js(&refs)
            }
        };
        let delta = if has("libraries") {
            0
        } else {
            intval(&text(query.get("delta")))
        };
        let Some(group) = groups.get(delta) else {
            return bad("Invalid filename.");
        };
        if text(group.get("type")) != "file" || group.get("preprocess") == Some(&Value::Bool(false))
        {
            return bad("The requested asset group is not aggregated.");
        }
        let generated = generate_hash(group, &ctx.docroot, &ctx.hash_salt);
        if generated != received_hash {
            return Ok(Delivery::Redirect(format!("{ext}_{generated}.{ext}")));
        }
        Ok(Delivery::Aggregate(match kind {
            AggregateKind::Css => optimize_css_group(group, &ctx.docroot),
            AggregateKind::Js => optimize_js_group(group, &ctx.docroot),
        }))
    }
}

/// PHP `is_numeric()` of a string.
fn is_numeric(s: &str) -> bool {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'));
    !t.is_empty()
        && t.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
        && t.parse::<f64>().is_ok()
}

/// `(int)` of a numeric string (the leading integer part); out of range
/// values give an index that no group has.
fn intval(s: &str) -> usize {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(usize::MAX)
}
