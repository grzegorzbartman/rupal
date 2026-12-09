# Taxonomy admin UI: module `taxonomy`

Crate: `modules/taxonomy` (`rupal-module-taxonomy`). Entity type, storage and access handler of
`taxonomy_term`: rupal-entity. Term page: the `taxonomy_term` view (modules/views).
PHP source: `core/modules/taxonomy/src/{VocabularyListBuilder,VocabularyForm,TermForm,TermStorage}.php`,
`src/Form/{OverviewTerms,TermDeleteForm,VocabularyDeleteForm,VocabularyResetForm}.php`.

## Pages

| Route | Controller ID | Rupal | Full page vs PHP (admin) |
|---|---|---|---|
| `entity.taxonomy_vocabulary.collection` | `entity_list.taxonomy_vocabulary` | table for one vocabulary; form `taxonomy_overview_vocabularies` (weights) for more | equal |
| `entity.taxonomy_vocabulary.overview_form` | `entity_form.taxonomy_vocabulary.overview` | `OverviewTermsForm` (`taxonomy_overview_terms`) | equal |
| `entity.taxonomy_vocabulary.add_form`, `.edit_form` | `entity_form.taxonomy_vocabulary.default` | `VocabularyForm` | add equal; edit: JS order |
| `entity.taxonomy_vocabulary.delete_form`, `.reset_form` | `entity_form.taxonomy_vocabulary.delete`, `.reset` | `VocabularyConfirmForm` | equal |
| `entity.taxonomy_term.add_form` | `Drupal\taxonomy\Controller\TaxonomyController.addForm` | `TermForm` | editor attachments missing |
| `entity.taxonomy_term.edit_form` | `entity_form.taxonomy_term.default` | `TermForm` | editor attachments missing |
| `entity.taxonomy_term.delete_form` | `entity_form.taxonomy_term.delete` | `TermDeleteForm` | equal |
| `entity.taxonomy_term.version_history` | `Drupal\Core\Entity\Controller\VersionHistoryController` | `revisions.rs` | rows equal (`parity/journeys/revisions-user`) |
| `entity.taxonomy_term.revision` | `Drupal\Core\Entity\Controller\EntityRevisionViewController` | `modules/views/src/term_revision.rs` (the term view builder) | status equal |
| `entity.taxonomy_term.revision_revert_form`, `.revision_delete_form` | `entity_form.taxonomy_term.revision-revert`, `.revision-delete` | `RevisionRevertForm`, `RevisionDeleteForm` (`rupal_entity_form::revision`) | rows equal |

Check: `scripts/parity-html-admin.sh` (`parity/scenarios-html-admin-full/040-taxonomy.yml`).

## How it works

- `tree::TreeData::load()` + `tree()`: `TermStorage::loadTree()` (data table joined with
  `taxonomy_term__parent`, `ORDER BY weight, name`, pre-order walk; a term with two parents
  appears twice). `tree::hierarchy()`: `getVocabularyHierarchyType()`.
- Overview: the paging walk of `OverviewTerms::buildForm()` (`page_rows()`, keys
  `tid:<tid>:<n>`, `#delta` = rows walked), hidden `tid`/`parent`/`depth` with the tabledrag
  settings, indentation markup of the theme's `indentation.html.twig`. Submit: PHP's weight
  walk (root weights by position, child weights per parent, changed parents), each changed
  term saved through rupal-entity (no new revision).
- `TermForm`: `relations` details (parent select from the tree without the term and its
  children, `?parent=` preset, weight), then the form display widgets of the base fields
  (`term_base_field_form_options()`: `description` falls back to `text_textarea`), revision
  fields, actions (`Save and go to list` without `?destination`). Save: name trimmed, parents
  re-keyed, `revision_created` set (and `revision_user` only for a new revision of an existing
  term, like the golden), path alias through `save_entity_path_alias()` (the edit form loads
  the stored alias and its `pid`).
- Delete: `Term::postDelete()` deletes children whose only parent was the term, and
  `taxonomy_index`/path alias rows.
- default_admin: theme alters `form_taxonomy_term_form_alter` (content layout) and
  `form_taxonomy_term_confirm_form_alter` in rupal-page.
- Help: `TaxonomyHooks::help()` for the vocabulary list (`rupal_page::help::Help`).
- Log rows (`log.rs`): the `taxonomy` channel rows of `TermForm::save()`,
  the term and vocabulary delete forms, `VocabularyForm::save()` and the reset form, with
  PHP's messages, severities, variables and edit links; written only with dblog.

## Journey

Term create/edit/reorder/delete/reset on the reference site: rows equal to PHP after each step.
The create/edit/delete part is `parity/journeys/taxonomy/journey.py` (run it
with the PHP and the Rupal URL and `compare.py <php out> php <rupal out> rupal`; terms
`cmt2-tax-<label>-*`, deleted by the journey's last step; it also compares
the journey's `taxonomy` `watchdog` rows, 27/27 table-steps on 2026-12-06, README in the folder). Clean-up: the journey deletes its terms (`cmt-*`) and resets the vocabulary to
alphabetical order (the baseline weights are all 0).
