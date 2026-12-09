# Rupal Admin: the admin pages

The admin pages in scope on Rupal's admin theme `rupal_admin` with Rupal's own templates, CSS and JS:
the 90 pages of `parity/scenarios-html-admin-full` (the admin pages of the PHP template era) and the links of
the admin menu and the admin index pages, as admin on a scratch site of `scripts/rupal-ui/site.sh`. Made by
`node scripts/screenshots-rupal-admin.js --url http://127.0.0.1:<port>`. A page is complete when it answers 200
with no `<!-- rupal: no template for X -->` marker, 0 axe-core violations of WCAG 2.x A/AA, 0 JS errors, 0 requests
below `/core/`, no BigPipe placeholder left and no horizontal scrolling at 1280 and 390 px. Screenshots: desktop
viewport 1280x800 at scale 1, 256 colors. The backlog table and the 501 list: [independence.md](../../../guides/independence.md) (13.7).

Pages: 141; complete 141.

| # | Page | URL | Source | Result | Notes |
|---|---|---|---|---|---|
| 062 | [Content](062-admin-content.png) | `/admin/content` | 010-full-page | complete |  |
| 063 | [Create Article](063-node-add-article.png) | `/node/add/article` | 010-full-page | complete |  |
| 064 | [Edit Article Admin pages article](064-node-1-edit.png) | `/node/1/edit` | 010-full-page | complete |  |
| 065 | [Admin pages article](065-node-1.png) | `/node/1` | 010-full-page | complete |  |
| 066 | [Content types](066-admin-structure-types.png) | `/admin/structure/types` | 010-full-page | complete |  |
| 067 | [Manage fields](067-admin-structure-types-manage-article-fields.png) | `/admin/structure/types/manage/article/fields` | 010-full-page | complete |  |
| 068 | [Block layout](068-admin-structure-block.png) | `/admin/structure/block` | 010-full-page | complete |  |
| 069 | [Edit menu Main navigation](069-admin-structure-menu-manage-main.png) | `/admin/structure/menu/manage/main` | 010-full-page | complete |  |
| 070 | [admin](070-user-1.png) | `/user/1` | 010-full-page | complete |  |
| 071 | [People](071-admin-people.png) | `/admin/people` | 010-full-page | complete |  |
| 072 | [People](072-admin-people-user-adm-status-1-role-administrator-permission.png) | `/admin/people?user=adm&status=1&role=administrator&permission=administer+nodes` | 010-full-page | complete |  |
| 073 | [admin](073-user-1-edit.png) | `/user/1/edit` | 010-full-page | complete |  |
| 074 | [Manage form display](074-admin-structure-types-manage-article-form-display.png) | `/admin/structure/types/manage/article/form-display` | 010-full-page | complete |  |
| 075 | [Are you sure you want to delete the content item Admin pages article?](075-node-1-delete.png) | `/node/1/delete` | 010-full-page | complete |  |
| 076 | [Structure](076-admin-structure.png) | `/admin/structure` | 010-full-page | complete |  |
| 077 | [Add content type](077-admin-structure-types-add.png) | `/admin/structure/types/add` | 010-full-page | complete |  |
| 078 | [Manage display](078-admin-structure-types-manage-article-display.png) | `/admin/structure/types/manage/article/display` | 010-full-page | complete |  |
| 079 | [Place block](079-admin-structure-block-library-rupal-front.png) | `/admin/structure/block/library/rupal_front` | 010-full-page | complete |  |
| 080 | [Menus](080-admin-structure-menu.png) | `/admin/structure/menu` | 010-full-page | complete |  |
| 081 | [Add user](081-admin-people-create.png) | `/admin/people/create` | 010-full-page | complete |  |
| 082 | [Configuration](082-admin-config.png) | `/admin/config` | 010-full-page | complete |  |
| 083 | [Extend](083-admin-modules.png) | `/admin/modules` | 010-full-page | complete |  |
| 084 | [Uninstall](084-admin-modules-uninstall.png) | `/admin/modules/uninstall` | 010-full-page | complete |  |
| 085 | [Views](085-admin-structure-views.png) | `/admin/structure/views` | 010-full-page | complete |  |
| 086 | [Help](086-admin-help.png) | `/admin/help` | 020-dblog-help | complete |  |
| 087 | [Node](087-admin-help-node.png) | `/admin/help/node` | 020-dblog-help | complete |  |
| 088 | [Block](088-admin-help-block.png) | `/admin/help/block` | 020-dblog-help | complete |  |
| 089 | [Help](089-admin-help-help.png) | `/admin/help/help` | 020-dblog-help | complete |  |
| 090 | [Database Logging](090-admin-help-dblog.png) | `/admin/help/dblog` | 020-dblog-help | complete |  |
| 091 | [Block Content](091-admin-help-block-content.png) | `/admin/help/block_content` | 020-dblog-help | complete |  |
| 092 | [Top 'access denied' errors](092-admin-reports-access-denied.png) | `/admin/reports/access-denied` | 020-dblog-help | complete |  |
| 093 | [Top 'access denied' errors](093-admin-reports-access-denied-order-message-sort-asc.png) | `/admin/reports/access-denied?order=Message&sort=asc` | 020-dblog-help | complete |  |
| 094 | [Top 'page not found' errors](094-admin-reports-page-not-found.png) | `/admin/reports/page-not-found` | 020-dblog-help | complete |  |
| 095 | [Are you sure you want to delete the recent logs?](095-admin-reports-dblog-confirm.png) | `/admin/reports/dblog/confirm` | 020-dblog-help | complete |  |
| 096 | [Recent log messages](096-admin-reports-dblog-type-rupal-parity-fixture.png) | `/admin/reports/dblog?type[]=rupal_parity_fixture` | 020-dblog-help | complete |  |
| 097 | [Recent log messages](097-admin-reports-dblog-type-rupal-parity-fixture-order-name-sor.png) | `/admin/reports/dblog?type[]=rupal_parity_fixture&order=name&sort=asc` | 020-dblog-help | complete |  |
| 098 | [Recent log messages](098-admin-reports-dblog-type-rupal-parity-fixture-type-page-not-.png) | `/admin/reports/dblog?type[]=rupal_parity_fixture&type[]=page+not+found&severity[]=3&severity[]=4` | 020-dblog-help | complete |  |
| 099 | [Block types](099-admin-structure-block-content.png) | `/admin/structure/block-content` | 030-block-content | complete |  |
| 100 | [Content blocks](100-admin-content-block.png) | `/admin/content/block` | 030-block-content | complete |  |
| 101 | [Add Basic block content block](101-block-add-basic.png) | `/block/add/basic` | 030-block-content | complete |  |
| 102 | [Add Basic block content block](102-block-add-basic-theme-rupal-front-region-content.png) | `/block/add/basic?theme=rupal_front&region=content` | 030-block-content | complete |  |
| 103 | [Taxonomy](103-admin-structure-taxonomy.png) | `/admin/structure/taxonomy` | 040-taxonomy | complete |  |
| 104 | [Tags](104-admin-structure-taxonomy-manage-tags-overview.png) | `/admin/structure/taxonomy/manage/tags/overview` | 040-taxonomy | complete |  |
| 105 | [Add vocabulary](105-admin-structure-taxonomy-add.png) | `/admin/structure/taxonomy/add` | 040-taxonomy | complete |  |
| 106 | [Edit vocabulary](106-admin-structure-taxonomy-manage-tags.png) | `/admin/structure/taxonomy/manage/tags` | 040-taxonomy | complete |  |
| 107 | [Are you sure you want to delete the vocabulary Tags?](107-admin-structure-taxonomy-manage-tags-delete.png) | `/admin/structure/taxonomy/manage/tags/delete` | 040-taxonomy | complete |  |
| 108 | [Are you sure you want to reset the vocabulary Tags to alphabetical order?](108-admin-structure-taxonomy-manage-tags-reset.png) | `/admin/structure/taxonomy/manage/tags/reset` | 040-taxonomy | complete |  |
| 109 | [Add term](109-admin-structure-taxonomy-manage-tags-add.png) | `/admin/structure/taxonomy/manage/tags/add` | 040-taxonomy | complete |  |
| 110 | [Edit term](110-taxonomy-term-1-edit.png) | `/taxonomy/term/1/edit` | 040-taxonomy | complete |  |
| 111 | [Are you sure you want to delete the taxonomy term Admin pages term?](111-taxonomy-term-1-delete.png) | `/taxonomy/term/1/delete` | 040-taxonomy | complete |  |
| 112 | [Content (Content)](112-admin-structure-views-view-content.png) | `/admin/structure/views/view/content` | 050-views-ui-edit | complete |  |
| 113 | [Files (File)](113-admin-structure-views-view-files.png) | `/admin/structure/views/view/files` | 050-views-ui-edit | complete |  |
| 114 | [Files (File)](114-admin-structure-views-view-files-edit-page-2.png) | `/admin/structure/views/view/files/edit/page_2` | 050-views-ui-edit | complete |  |
| 115 | [Promoted Content (Content)](115-admin-structure-views-view-promoted-content.png) | `/admin/structure/views/view/promoted_content` | 050-views-ui-edit | complete |  |
| 116 | [Promoted Content (Content)](116-admin-structure-views-view-promoted-content-edit-feed-1.png) | `/admin/structure/views/view/promoted_content/edit/feed_1` | 050-views-ui-edit | complete |  |
| 117 | [Taxonomy term (Content)](117-admin-structure-views-view-taxonomy-term.png) | `/admin/structure/views/view/taxonomy_term` | 050-views-ui-edit | complete |  |
| 118 | [People (User)](118-admin-structure-views-view-user-admin-people.png) | `/admin/structure/views/view/user_admin_people` | 050-views-ui-edit | complete |  |
| 119 | [Content blocks (Content block)](119-admin-structure-views-view-block-content.png) | `/admin/structure/views/view/block_content` | 050-views-ui-edit | complete |  |
| 120 | [Watchdog (Log entries)](120-admin-structure-views-view-watchdog.png) | `/admin/structure/views/view/watchdog` | 050-views-ui-edit | complete |  |
| 121 | [Page: The title of this view](121-admin-structure-views-nojs-display-content-page-1-title.png) | `/admin/structure/views/nojs/display/content/page_1/title` | 050-views-ui-edit | complete |  |
| 122 | [File usage: The title of this view](122-admin-structure-views-nojs-display-files-page-2-title.png) | `/admin/structure/views/nojs/display/files/page_2/title` | 050-views-ui-edit | complete |  |
| 123 | [Menu Linkset Settings](123-admin-config-services-linkset.png) | `/admin/config/services/linkset` | 060-config-forms | complete |  |
| 124 | [Maintenance mode](124-admin-config-development-maintenance.png) | `/admin/config/development/maintenance` | 060-config-forms | complete |  |
| 125 | [Cron](125-admin-config-system-cron.png) | `/admin/config/system/cron` | 060-config-forms | complete |  |
| 126 | [Image toolkit](126-admin-config-media-image-toolkit.png) | `/admin/config/media/image-toolkit` | 060-config-forms | complete |  |
| 127 | [File system](127-admin-config-media-file-system.png) | `/admin/config/media/file-system` | 060-config-forms | complete |  |
| 128 | [Basic site settings](128-admin-config-system-site-information.png) | `/admin/config/system/site-information` | 060-config-forms | complete |  |
| 129 | [Regional settings](129-admin-config-regional-settings.png) | `/admin/config/regional/settings` | 060-config-forms | complete |  |
| 130 | [Development settings](130-admin-config-development-settings.png) | `/admin/config/development/settings` | 060-config-forms | complete |  |
| 131 | [Account settings](131-admin-config-people-accounts.png) | `/admin/config/people/accounts` | 060-config-forms | complete |  |
| 132 | [Role settings](132-admin-people-role-settings.png) | `/admin/people/role-settings` | 060-config-forms | complete |  |
| 133 | [Views settings](133-admin-structure-views-settings.png) | `/admin/structure/views/settings` | 060-config-forms | complete |  |
| 134 | [Advanced Views settings](134-admin-structure-views-settings-advanced.png) | `/admin/structure/views/settings/advanced` | 060-config-forms | complete |  |
| 135 | [Navigation settings](135-admin-config-user-interface-navigation-settings.png) | `/admin/config/user-interface/navigation/settings` | 060-config-forms | complete |  |
| 136 | [Manage fields](136-admin-config-people-accounts-fields.png) | `/admin/config/people/accounts/fields` | 070-field-ui | complete |  |
| 137 | [Add field](137-admin-config-people-accounts-fields-add-field.png) | `/admin/config/people/accounts/fields/add-field` | 070-field-ui | complete |  |
| 138 | [Manage display](138-admin-config-people-accounts-display.png) | `/admin/config/people/accounts/display` | 070-field-ui | complete |  |
| 139 | [Manage fields](139-admin-structure-block-content-manage-basic-fields.png) | `/admin/structure/block-content/manage/basic/fields` | 070-field-ui | complete |  |
| 140 | [Add field](140-admin-structure-block-content-manage-basic-fields-add-field.png) | `/admin/structure/block-content/manage/basic/fields/add-field` | 070-field-ui | complete |  |
| 141 | [Manage display](141-admin-structure-block-content-manage-basic-display.png) | `/admin/structure/block-content/manage/basic/display` | 070-field-ui | complete |  |
| 142 | [Manage fields](142-admin-structure-taxonomy-manage-tags-overview-fields.png) | `/admin/structure/taxonomy/manage/tags/overview/fields` | 070-field-ui | complete |  |
| 143 | [Add field](143-admin-structure-taxonomy-manage-tags-overview-fields-add-fie.png) | `/admin/structure/taxonomy/manage/tags/overview/fields/add-field` | 070-field-ui | complete |  |
| 144 | [Manage display](144-admin-structure-taxonomy-manage-tags-overview-display.png) | `/admin/structure/taxonomy/manage/tags/overview/display` | 070-field-ui | complete |  |
| 145 | [Add field](145-admin-structure-types-manage-article-fields-add-field.png) | `/admin/structure/types/manage/article/fields/add-field` | 070-field-ui | complete |  |
| 146 | [Community announcements](146-admin-announcements-feed.png) | `/admin/announcements_feed` | 080-announcements | complete |  |
| 147 | [Details](147-admin-reports-dblog-event-1.png) | `/admin/reports/dblog/event/1` | 020-dblog-help | complete |  |
| 148 | [Add text format](148-admin-config-content-formats-add.png) | `/admin/config/content/formats/add` | d88r8 | complete |  |
| 149 | [Restricted HTML](149-admin-config-content-formats-manage-restricted-html.png) | `/admin/config/content/formats/manage/restricted_html` | d88r8 | complete |  |
| 150 | [Basic HTML](150-admin-config-content-formats-manage-basic-html.png) | `/admin/config/content/formats/manage/basic_html` | d88r8 | complete |  |
| 151 | [Are you sure you want to disable the text format Restricted HTML?](151-admin-config-content-formats-manage-restricted-html-disable.png) | `/admin/config/content/formats/manage/restricted_html/disable` | d88r8 | complete |  |
| 152 | [Add comment type](152-admin-structure-comment-types-add.png) | `/admin/structure/comment/types/add` | d88r8 | complete |  |
| 153 | [Edit Default comments comment type](153-admin-structure-comment-manage-comment.png) | `/admin/structure/comment/manage/comment` | d88r8 | complete |  |
| 154 | [Delete](154-admin-structure-comment-manage-comment-delete.png) | `/admin/structure/comment/manage/comment/delete` | d88r8 | complete |  |
| 155 | [Add responsive image style](155-admin-config-media-responsive-image-style-add.png) | `/admin/config/media/responsive-image-style/add` | d88r8 | complete |  |
| 156 | [Choose view mode entity type](156-admin-structure-display-modes-view-add.png) | `/admin/structure/display-modes/view/add` | d88r8 | complete |  |
| 157 | [Add new Content view mode](157-admin-structure-display-modes-view-add-node.png) | `/admin/structure/display-modes/view/add/node` | d88r8 | complete |  |
| 158 | [Edit view mode](158-admin-structure-display-modes-view-manage-node-teaser.png) | `/admin/structure/display-modes/view/manage/node.teaser` | d88r8 | complete |  |
| 159 | [Are you sure you want to delete the view mode Teaser?](159-admin-structure-display-modes-view-manage-node-teaser-delete.png) | `/admin/structure/display-modes/view/manage/node.teaser/delete` | d88r8 | complete |  |
| 160 | [Choose form mode entity type](160-admin-structure-display-modes-form-add.png) | `/admin/structure/display-modes/form/add` | d88r8 | complete |  |
| 161 | [Add new User form mode](161-admin-structure-display-modes-form-add-user.png) | `/admin/structure/display-modes/form/add/user` | d88r8 | complete |  |
| 162 | [Export](162-admin-config-development-configuration-full-export.png) | `/admin/config/development/configuration/full/export` | d88r8 | complete |  |
| 163 | [Single export](163-admin-config-development-configuration-single-export.png) | `/admin/config/development/configuration/single/export` | d88r8 | complete |  |
| 164 | [Single export](164-admin-config-development-configuration-single-export-system-.png) | `/admin/config/development/configuration/single/export/system.simple/system.site` | d88r8 | complete |  |
| 165 | [Rupal Front](165-admin-appearance-settings-rupal-front.png) | `/admin/appearance/settings/rupal_front` | d88r8 | complete |  |
| 166 | [Rupal Admin](166-admin-appearance-settings-rupal-admin.png) | `/admin/appearance/settings/rupal_admin` | d88r8 | complete |  |
| 167 | [Single import](167-admin-config-development-configuration-single-import.png) | `/admin/config/development/configuration/single/import` | d88r9 | complete |  |
| 168 | [Import](168-admin-config-development-configuration-full-import.png) | `/admin/config/development/configuration/full/import` | d88r9 | complete |  |
| 169 | [Full HTML](169-admin-config-content-formats-manage-full-html.png) | `/admin/config/content/formats/manage/full_html` | d88r9 | complete |  |
| 170 | [Add content](170-node-add.png) | `/node/add` | menu:/admin | complete |  |
| 171 | [Create Basic page](171-node-add-page.png) | `/node/add/page` | menu:/admin | complete |  |
| 172 | [Files](172-admin-content-files.png) | `/admin/content/files` | menu:/admin | complete |  |
| 173 | [Welcome to Rupal](173-admin-welcome.png) | `/admin/welcome` | menu:/admin | complete |  |
| 174 | [Comments](174-admin-content-comment.png) | `/admin/content/comment` | menu:/admin | complete |  |
| 175 | [Comment types](175-admin-structure-comment.png) | `/admin/structure/comment` | menu:/admin | complete |  |
| 176 | [Form modes](176-admin-structure-display-modes-form.png) | `/admin/structure/display-modes/form` | menu:/admin | complete |  |
| 177 | [View modes](177-admin-structure-display-modes-view.png) | `/admin/structure/display-modes/view` | menu:/admin | complete |  |
| 178 | [Appearance](178-admin-appearance.png) | `/admin/appearance` | menu:/admin | complete |  |
| 179 | [Text formats and editors](179-admin-config-content-formats.png) | `/admin/config/content/formats` | menu:/admin | complete |  |
| 180 | [Edit layout for Navigation](180-admin-config-user-interface-navigation-block.png) | `/admin/config/user-interface/navigation-block` | menu:/admin | complete |  |
| 181 | [Performance](181-admin-config-development-performance.png) | `/admin/config/development/performance` | menu:/admin | complete |  |
| 182 | [Logging and errors](182-admin-config-development-logging.png) | `/admin/config/development/logging` | menu:/admin | complete |  |
| 183 | [Synchronize](183-admin-config-development-configuration.png) | `/admin/config/development/configuration` | menu:/admin | complete |  |
| 184 | [Image styles](184-admin-config-media-image-styles.png) | `/admin/config/media/image-styles` | menu:/admin | complete |  |
| 185 | [Responsive image styles](185-admin-config-media-responsive-image-style.png) | `/admin/config/media/responsive-image-style` | menu:/admin | complete |  |
| 186 | [URL aliases](186-admin-config-search-path.png) | `/admin/config/search/path` | menu:/admin | complete |  |
| 187 | [Date and time formats](187-admin-config-regional-date-time.png) | `/admin/config/regional/date-time` | menu:/admin | complete |  |
| 188 | [Reports](188-admin-reports.png) | `/admin/reports` | menu:/admin | complete |  |
| 189 | [Status report](189-admin-reports-status.png) | `/admin/reports/status` | menu:/admin | complete |  |
| 190 | [Available updates](190-admin-reports-updates.png) | `/admin/reports/updates` | menu:/admin | complete |  |
| 191 | [Recent log messages](191-admin-reports-dblog.png) | `/admin/reports/dblog` | menu:/admin | complete |  |
| 192 | [Field list](192-admin-reports-fields.png) | `/admin/reports/fields` | menu:/admin | complete |  |
| 193 | [Views plugins](193-admin-reports-views-plugins.png) | `/admin/reports/views-plugins` | menu:/admin | complete |  |
| 194 | [Administration](194-admin.png) | `/admin` | menu:/admin | complete |  |
| 195 | [Administration](195-admin-index.png) | `/admin/index` | menu:/admin | complete |  |
| 196 | [Display modes](196-admin-structure-display-modes.png) | `/admin/structure/display-modes` | menu:/admin/structure | complete |  |
| 197 | [Permissions](197-admin-people-permissions.png) | `/admin/people/permissions` | menu:/admin/people | complete |  |
| 198 | [Roles](198-admin-people-roles.png) | `/admin/people/roles` | menu:/admin/people | complete |  |
| 199 | [admin](199-user-1-edit-destination-admin-people.png) | `/user/1/edit?destination=/admin/people` | menu:/admin/people | complete |  |
| 200 | [Appearance settings](200-admin-appearance-settings.png) | `/admin/appearance/settings` | menu:/admin/appearance | complete |  |
| 201 | [Getting started with Rupal](201-admin-help-topic-core-getting-started.png) | `/admin/help/topic/core.getting_started` | help topics | complete |  |
| 202 | [Content structure](202-admin-help-topic-core-content-structure.png) | `/admin/help/topic/core.content_structure` | help topics | complete |  |

## Journey

Client behavior of these pages; each step checks its effect, then axe, JS errors, `/core/` requests and
missing templates (all 0).

| # | Step | URL | axe | Notes |
|---|---|---|---|---|
| 203 | [node-add-list](203-node-add-list.png) | `/node/add` | 0 | Add content (node.add_page): the content types the admin may create, each with its description; the "Article" link opens the article form. |
| 204 | [extend-filter](204-extend-filter.png) | `/admin/modules` | 0 | Extend: typing "views" in the filter leaves the Views and Views UI rows; empty packages hide. |
| 205 | [extend-details](205-extend-details.png) | `/admin/modules` | 0 | Extend: a module's description opens: machine name, version, requires, help and permission links. |
| 206 | [uninstall-filter](206-uninstall-filter.png) | `/admin/modules/uninstall` | 0 | Uninstall: the filter "block" leaves the block modules; the reasons that prevent an uninstall show under the description. |
| 207 | [views-list-filter](207-views-list-filter.png) | `/admin/structure/views` | 0 | Views list: the filter "people" leaves the People view (name, machine name, description and display paths are searched). |
| 208 | [views-edit-add-display](208-views-edit-add-display.png) | `/admin/structure/views/view/content` | 0 | Views UI edit: the display bar (display tabs, the "Add" display menu, view actions); the "Add" menu open. |
| 209 | [views-edit-display-actions](209-views-edit-display-actions.png) | `/admin/structure/views/view/content` | 0 | Views UI edit: the display actions as a dropbutton ("View Page", then Duplicate, Delete, Disable ...). |
| 210 | [block-library-filter](210-block-library-filter.png) | `/admin/structure/block/library/rupal_front` | 0 | Place block (the block library of Rupal Front, now reachable for a Rupal theme): the filter "menu" leaves the menu blocks. |
| 211 | [term-edit-vertical-tabs](211-term-edit-vertical-tabs.png) | `/taxonomy/term/1/edit` | 0 | Term form: the "Revision information" tab shows its pane (a container with #states inside the tab hid the whole tab before). |
| 212 | [form-display-tabledrag](212-form-display-tabledrag.png) | `/admin/structure/types/manage/article/form-display` | 0 | Manage form display: drag handles (tabledrag of field_ui_table), the weight column hidden, Rupal's settings icon on the plugin settings buttons. |
| 213 | [appearance-themes](213-appearance-themes.png) | `/admin/appearance` | 0 | Appearance: the installed Rupal themes as cards (the default theme first, its "default theme" note), the Drupal themes uninstalled without operations, the administration theme form. |
| 214 | [permissions-filter](214-permissions-filter.png) | `/admin/people/permissions` | 0 | Permissions: the matrix of permissions and roles; the filter "url aliases" leaves the path permissions. |
| 215 | [roles-tabledrag](215-roles-tabledrag.png) | `/admin/people/roles` | 0 | Roles: the draggable list (drag handles, the weight column hidden) with "Edit", "Edit permissions" and "Delete". |
| 216 | [image-style-effects](216-image-style-effects.png) | `/admin/config/media/image-styles/manage/large` | 0 | Edit image style: the effects with their summaries (drag handles), the "Select a new effect" list and "Add". |
| 217 | [path-alias-filter](217-path-alias-filter.png) | `/admin/config/search/path?search=admin` | 0 | URL aliases: the filter form ("Filter aliases") reloads the list with ?search=. |
| 218 | [dblog-top-sorted](218-dblog-top-sorted.png) | `/admin/reports/page-not-found?sort=asc&order=Message` | 0 | Top "page not found" errors sorted by Message through the header link. |

Generated 2026-12-04T14:29:31Z against http://127.0.0.1:8097. Details: `results.json`.
