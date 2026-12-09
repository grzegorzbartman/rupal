//! `Drupal\system\Controller\Http4xxController`.

use std::borrow::Cow;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

fn markup(text: &str) -> MainContent {
    // $this->t(...) is a TranslatableMarkup: printed as is.
    MainContent {
        element: Element::markup(text),
        title: None,
        parameters: Vec::new(),
    }
}

/// `Http4xxController::on4xx()`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\Http4xxController.on4xx", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\Http4xxController::on4xx"),
})]
#[derive(Debug)]
pub struct On4xx;

impl CreatePlugin<Controller> for On4xx {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for On4xx {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(markup("A client error happened"))
    }
}

/// `Http4xxController::on401()`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\Http4xxController.on401", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\Http4xxController::on401"),
})]
#[derive(Debug)]
pub struct On401;

impl CreatePlugin<Controller> for On401 {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for On401 {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(markup("Log in to access this page."))
    }
}

/// `Http4xxController::on403()`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\Http4xxController.on403", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\Http4xxController::on403"),
})]
#[derive(Debug)]
pub struct On403;

impl CreatePlugin<Controller> for On403 {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for On403 {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(markup("You are not authorized to access this page."))
    }
}

/// `Http4xxController::on404()`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\Http4xxController.on404", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\Http4xxController::on404"),
})]
#[derive(Debug)]
pub struct On404;

impl CreatePlugin<Controller> for On404 {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for On404 {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(markup("The requested page could not be found."))
    }
}
