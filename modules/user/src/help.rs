//! `UserHooks::help()` (the Field UI, role and
//! permission routes; `help.page.user`). The texts go through `t()` with PHP's
//! source strings.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// `UserHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    if args.route_name == "help.page.user" {
        return Ok(Some(page(&*args)));
    }
    let u = |path: &str| Value::str(&args.url(path));
    let p = |t: String| Some(format!("<p>{t}</p>"));
    Ok(match args.route_name {
        "user.admin_create" => p(t(
            "This web page allows administrators to register new users. Users' email addresses and usernames must be unique.",
            &[],
        )),
        "user.admin_permissions" => p(t(
            "Permissions let you control what users can do and see on your site. You can define a specific set of permissions for each role. (See the <a href=\":role\">Roles</a> page to create a role.) Any permissions granted to the Authenticated user role will be given to any user who is logged in to your site. On the <a href=\":settings\">Role settings</a> page, you can make any role into an Administrator role for the site, meaning that role will be granted all permissions. You should be careful to ensure that only trusted users are given this access and level of control of your site.",
            &[
                (":role", u("/admin/people/roles")),
                (":settings", u("/admin/people/role-settings")),
            ],
        )),
        "entity.user_role.collection" => p(t(
            "A role defines a group of users that have certain privileges. These privileges are defined on the <a href=\":permissions\">Permissions page</a>. Here, you can define the names and the display sort order of the roles on your site. It is recommended to order roles from least permissive (for example, Anonymous user) to most permissive (for example, Administrator user). Users who are not logged in have the Anonymous user role. Users who are logged in have the Authenticated user role, plus any other roles granted to their user account.",
            &[(":permissions", u("/admin/people/permissions"))],
        )),
        "entity.user.field_ui_fields" => p(t(
            "This form lets administrators add and edit fields for storing user data.",
            &[],
        )),
        "entity.entity_form_display.user.default" => p(t(
            "This form lets administrators configure how form fields should be displayed when editing a user profile.",
            &[],
        )),
        "entity.entity_view_display.user.default" => p(t(
            "This form lets administrators configure how fields should be displayed when rendering a user profile page.",
            &[],
        )),
        _ => None,
    })
}

/// The text of `help.page.user`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let accounts = url_value(env, "/admin/config/people/accounts");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The User module allows users to register, log in, and log out. It also allows users with proper permissions to manage user roles and permissions. For more information, see the <a href=\":user_docs\">online documentation for the User module</a>.", &[(":user_docs", Value::str("https://www.drupal.org/documentation/modules/user"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Creating and managing users", &[])));
    o.push_str(&el("dd", &t("Through the <a href=\":people\">People administration page</a> you can add and cancel user accounts and assign users to roles. By editing one particular user you can change their username, email address, password, and information in other fields.", &[(":people", url_value(env, "/admin/people"))])));
    o.push_str(&el("dt", &t("Configuring user roles", &[])));
    o.push_str(&el("dd", &t("<em>Roles</em> are used to group and classify users; each user can be assigned one or more roles. Typically there are two pre-defined roles: <em>Anonymous user</em> (users that are not logged in), and <em>Authenticated user</em> (users that are registered and logged in). Depending on how your site was set up, an <em>Administrator</em> role may also be available: users with this role will automatically be assigned any new permissions whenever a module is installed. You can create additional roles on the <a href=\":roles\">Roles administration page</a>.", &[(":roles", url_value(env, "/admin/people/roles"))])));
    o.push_str(&el("dt", &t("Setting permissions", &[])));
    o.push_str(&el("dd", &t("After creating roles, you can set permissions for each role on the <a href=\":permissions_user\">Permissions page</a>. Granting a permission allows users who have been assigned a particular role to perform an action on the site, such as viewing content, editing or creating  a particular type of content, administering settings for a particular module, or using a particular function of the site (such as search).", &[(":permissions_user", url_value(env, "/admin/people/permissions"))])));
    o.push_str(&el("dt", &t("Other permissions pages", &[])));
    o.push_str(&el("dd", &t("The main Permissions page can be overwhelming, so each module that defines permissions has its own page for setting them. There are links to these pages on the <a href=\":modules\">Extend page</a>. When editing a content type, vocabulary, etc., there is also a Manage permissions tab for permissions related to that configuration.", &[(":modules", url_value(env, "/admin/modules"))])));
    o.push_str(&el("dt", &t("Managing account settings", &[])));
    o.push_str(&el("dd", &t("The <a href=\":accounts\">Account settings page</a> allows you to manage settings for the displayed name of the Anonymous user role, personal contact forms, user registration settings, and account cancellation settings. On this page you can also manage settings for account personalization, and adapt the text for the email messages that users receive when they register or request a password recovery. You may also set which role is automatically assigned new permissions whenever a module is installed (the Administrator role).", &[(":accounts", accounts.clone())])));
    o.push_str(&el("dt", &t("Managing user account fields", &[])));
    o.push_str(&el("dd", &t("Because User accounts are an entity type, you can extend them by adding fields through the Manage fields tab on the <a href=\":accounts\">Account settings page</a>. By adding fields for e.g., a picture, a biography, or address, you can a create a custom profile for the users of the website. For background information on entities and fields, see the <a href=\":field_help\">Field module help page</a>.", &[(":field_help", help_url_if(env, "field")), (":accounts", accounts)])));
    o.push_str("</dl>");
    o
}
