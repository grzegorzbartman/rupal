# Rupal demo site (`demo_umami`, theme `rupal_demo`)

Written by `scripts/screenshots-rupal-demo.js`: `rupal site:install demo_umami` on SQLite
(`scripts/rupal-ui/demo-site.sh`), `rupal serve` without a docroot. Viewport 1280x800 or 390x844 at scale 1, 256 colors.

| Variant | Pages | Expected status | axe A/AA violations | `/core/` requests | Missing templates | JS errors |
|---|---|---|---|---|---|---|
| light | 24 | 24/24 | 0 | 0 | 0 | 0 |
| mobile | 24 | 24/24 | 0 | 0 | 0 | 0 |
| dark | 24 | 24/24 | 0 | 0 | 0 | 0 |

Journey: 14/14 steps passed.

- ok: menu button shown on a phone
- ok: navigation hidden before the button
- ok: navigation open after the button
- ok: aria-expanded true
- ok: Escape closes the menu
- ok: a card opens its recipe (Chickpea and tomato curry -> http://127.0.0.1:8196/en/recipes/chickpea-tomato-curry)
- ok: the switcher opens the Spanish translation (/es/recetas/curry-de-garbanzos-y-tomate)
- ok: the Spanish menu (Main navigation Inicio Artículos Recetas)
- ok: log in (http://127.0.0.1:8196/en/user/1?check_logged_in=1)
- ok: the recipe page names its node (14)
- ok: recipe edit form (200)
- ok: translations overview lists English and Spanish (200)
- ok: a saved page shows its new title (About Rupal Kitchen (edited))
- ok: its Spanish translation keeps its title (Acerca de Rupal Kitchen)

| Screenshot | Page |
|---|---|
| [01-front.png](01-front.png) | / (light) |
| [02-recipes.png](02-recipes.png) | /recipes (light) |
| [03-recipe.png](03-recipe.png) | /recipes/roasted-squash-soup (light) |
| [04-articles.png](04-articles.png) | /articles (light) |
| [05-article.png](05-article.png) | /articles/five-pantry-staples (light) |
| [06-about.png](06-about.png) | /about (light) |
| [07-category.png](07-category.png) | /taxonomy/term/1 (light) |
| [08-login.png](08-login.png) | /user/login (light) |
| [09-not-found.png](09-not-found.png) | /no-such-page (light) |
| [10-front-es.png](10-front-es.png) | /es (light) |
| [11-recipes-es.png](11-recipes-es.png) | /es/recipes (light) |
| [12-recipe-es.png](12-recipe-es.png) | /es/recetas/sopa-de-calabaza-asada (light) |
| [13-article-es.png](13-article-es.png) | /es/articulos/cinco-basicos-de-despensa (light) |
| [14-front-mobile.png](14-front-mobile.png) | / (mobile) |
| [15-recipe-mobile.png](15-recipe-mobile.png) | /recipes/roasted-squash-soup (mobile) |
| [16-front-es-mobile.png](16-front-es-mobile.png) | /es (mobile) |
| [17-article-es-mobile.png](17-article-es-mobile.png) | /es/articulos/cinco-basicos-de-despensa (mobile) |
| [18-front-dark.png](18-front-dark.png) | / (dark) |
| [19-recipe-dark.png](19-recipe-dark.png) | /recipes/roasted-squash-soup (dark) |
| [20-front-es-dark.png](20-front-es-dark.png) | /es (dark) |
| [21-article-es-dark.png](21-article-es-dark.png) | /es/articulos/cinco-basicos-de-despensa (dark) |
| [22-menu-open-mobile.png](22-menu-open-mobile.png) | the phone menu, open |
| [23-switched-to-spanish.png](23-switched-to-spanish.png) | after the language switcher: the Spanish recipe |
| [24-recipe-edit.png](24-recipe-edit.png) | the recipe edit form (rupal_admin) |
| [25-recipe-translations.png](25-recipe-translations.png) | the translations overview of a recipe |
