//! Rupal port of the Drupal core module `jsonapi`, read side (`docs/guides/modules/jsonapi.md`).
//!
//! - [`resource_type`]: `ResourceTypeRepository` from config;
//! - [`routes`]: `Routes::routes()` through the `RoutesAlter` hook;
//! - [`controller`]: `EntryPoint::index()` and the GET methods of
//!   `EntityResource` as [`rupal_page::api::ApiController`] plugins;
//! - [`resource`]: loading, access, resource object normalization;
//! - [`query`]: filter, sort, page, include and fields parameters;
//! - [`document`]: links, query strings and error objects;
//! - [`request_validator`]: `JsonApiRequestValidator` (custom query parameter names).

use std::borrow::Cow;

use rupal_page::api::{ApiController, ApiControllerDefinition, ApiFuture, ApiHandler, ApiRequest};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

rupal_hook::module!("jsonapi");

pub mod controller;
pub mod document;
pub mod query;
pub mod request_validator;
pub mod resource;
pub mod resource_type;
pub mod revisions;
pub mod routes;
pub mod upload;
pub mod user_cancel;
pub mod write;

use controller::Op;
use write::WriteOp;

// The five controllers are written out without `macro_rules!`: rustfmt is not
// idempotent on `#[plugin(..., definition = Struct { .. })]` inside a macro.

/// `Drupal\jsonapi\Controller\EntryPoint.index`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntryPoint.index", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::ENTRY_POINT),
})]
#[derive(Debug)]
pub struct EntryPointIndex;

impl CreatePlugin<ApiController> for EntryPointIndex {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for EntryPointIndex {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::EntryPoint, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.getCollection`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.getCollection", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::GET_COLLECTION),
})]
#[derive(Debug)]
pub struct GetCollection;

impl CreatePlugin<ApiController> for GetCollection {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for GetCollection {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::Collection, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.getIndividual`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.getIndividual", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::GET_INDIVIDUAL),
})]
#[derive(Debug)]
pub struct GetIndividual;

impl CreatePlugin<ApiController> for GetIndividual {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for GetIndividual {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::Individual, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.getRelated`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.getRelated", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::GET_RELATED),
})]
#[derive(Debug)]
pub struct GetRelated;

impl CreatePlugin<ApiController> for GetRelated {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for GetRelated {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::Related, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.getRelationship`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.getRelationship", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::GET_RELATIONSHIP),
})]
#[derive(Debug)]
pub struct GetRelationship;

impl CreatePlugin<ApiController> for GetRelationship {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for GetRelationship {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::Relationship, request))
    }
}

/// `Drupal\jsonapi\Controller\FileUpload.handleFileUploadForNewResource`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\FileUpload.handleFileUploadForNewResource", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::FILE_UPLOAD_NEW),
})]
#[derive(Debug)]
pub struct FileUploadNew;

impl CreatePlugin<ApiController> for FileUploadNew {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for FileUploadNew {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::FileUpload, request))
    }
}

/// `Drupal\jsonapi\Controller\FileUpload.handleFileUploadForExistingResource`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\FileUpload.handleFileUploadForExistingResource", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::FILE_UPLOAD_EXISTING),
})]
#[derive(Debug)]
pub struct FileUploadExisting;

impl CreatePlugin<ApiController> for FileUploadExisting {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for FileUploadExisting {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(controller::handle(Op::FileUpload, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.createIndividual`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.createIndividual", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::CREATE_INDIVIDUAL),
})]
#[derive(Debug)]
pub struct CreateIndividual;

impl CreatePlugin<ApiController> for CreateIndividual {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for CreateIndividual {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::Create, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.patchIndividual`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.patchIndividual", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::PATCH_INDIVIDUAL),
})]
#[derive(Debug)]
pub struct PatchIndividual;

impl CreatePlugin<ApiController> for PatchIndividual {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for PatchIndividual {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::Patch, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.deleteIndividual`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.deleteIndividual", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::DELETE_INDIVIDUAL),
})]
#[derive(Debug)]
pub struct DeleteIndividual;

impl CreatePlugin<ApiController> for DeleteIndividual {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for DeleteIndividual {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::Delete, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.addToRelationshipData`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.addToRelationshipData", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::ADD_TO_RELATIONSHIP),
})]
#[derive(Debug)]
pub struct AddToRelationshipData;

impl CreatePlugin<ApiController> for AddToRelationshipData {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for AddToRelationshipData {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::RelationshipAdd, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.replaceRelationshipData`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.replaceRelationshipData", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::REPLACE_RELATIONSHIP),
})]
#[derive(Debug)]
pub struct ReplaceRelationshipData;

impl CreatePlugin<ApiController> for ReplaceRelationshipData {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for ReplaceRelationshipData {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::RelationshipReplace, request))
    }
}

/// `Drupal\jsonapi\Controller\EntityResource.removeFromRelationshipData`.
#[plugin(ApiController, id = "Drupal\\jsonapi\\Controller\\EntityResource.removeFromRelationshipData", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::REMOVE_FROM_RELATIONSHIP),
})]
#[derive(Debug)]
pub struct RemoveFromRelationshipData;

impl CreatePlugin<ApiController> for RemoveFromRelationshipData {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for RemoveFromRelationshipData {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(write::handle(WriteOp::RelationshipRemove, request))
    }
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("jsonapi", include_str!("../default_config/jsonapi.yml"));

// Update registrations of the module.
pub mod help;
mod updates;
