# Third-party notices

Rupal is licensed under the GNU Affero General Public License, version 3 or later (`LICENSE`). The following parts of this repository
come from other projects and keep their own licenses.

| Material | Where | License | Notice |
|---|---|---|---|
| Drupal core 12.0.0-rc1: transliteration tables (data compiled into Rupal) | `crates/rupal-component/src/transliteration_data.rs` | GPL-2.0-or-later | Copyright Drupal contributors, https://www.drupal.org |
| Drupal core 12.0.0-rc1: copies of Twig templates, `*.routing.yml`, `*.libraries.yml`, `*.info.yml`, default configuration and other files used as test fixtures | `crates/*/tests/fixtures/`, `modules/*/tests/fixtures/` (list: `docs/guides/independence.md` section 9) | GPL-2.0-or-later | Copyright Drupal contributors, https://www.drupal.org |
| Twig 3.31.1 test suite | `crates/rupal-twig/tests/conformance/twig-3.31.1/` | BSD-3-Clause | `crates/rupal-twig/tests/conformance/twig-3.31.1/LICENSE` |
| htmx 2.0.4 | `themes/rupal_base/files/js/htmx.min.js` | 0BSD | `themes/rupal_base/files/js/htmx.LICENSE.txt` |
| ProseMirror (bundle) | `themes/rupal_base/files/js/prosemirror.min.js` | MIT | `themes/rupal_base/files/js/prosemirror.LICENSE.txt` |
| Inter 4.1 font | `themes/rupal_base/files/fonts/InterVariable.woff2` | SIL Open Font License 1.1 | `themes/rupal_base/files/fonts/InterVariable.LICENSE.txt` |
| Rust crates (dependencies, not in this repository) | `Cargo.lock` | MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 and others | `cargo deny list`; the allowed licenses are in `deny.toml` |

Drupal is a registered trademark of Dries Buytaert. Rupal is not affiliated with or endorsed by
the Drupal project or the Drupal Association.
