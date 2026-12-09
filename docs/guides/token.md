# Token service

Crate: `crates/rupal-token`. Source: `core/lib/Drupal/Core/Utility/Token.php`,
`core/modules/{system,node,user}/src/Hook/*TokensHooks.php`,
`core/modules/user/src/OneTimeAuthentication.php`.

## Use

```rust
use rupal_token::{CacheableMetadata, Token, TokenData, TokenDataItem, TokenOptions};

let token = Token::new(snapshot.hooks(), &env);          // env: impl TokenEnvironment
let data = TokenData::new().with("node", TokenDataItem::Node(node));
let mut meta = CacheableMetadata::new();
let html = token.replace("[node:title] by [node:author]", &data, &TokenOptions::default(), &mut meta)?;
let text = token.replace_plain(&body, &data, &TokenOptions { clear: true, ..Default::default() }, &mut meta)?;
```

- `replace()` escapes plain values (`Html::escape()`) and keeps markup
  (`TokenValue::Markup`: `t()` strings, `processed` text, the slogan).
- `replace_plain()` turns markup into plain text (`strip_tags()` +
  `Html::decodeEntities()`).
- `TokenOptions::callback` alters the final replacements (user mails:
  `rupal_module_user::tokens::one_time_tokens`).
- `meta` gets the bubbled cache tags, contexts and max-age of PHP.

## Implement tokens in a module

```rust
#[rupal_hook::hook(rupal_token::TokensHook)]
pub fn tokens(args: &mut TokensArgs<'_>) -> Result<Replacements, TokenError> {
    let env = args.service.env();          // not args.env(): it borrows args
    ...
    // chained tokens: args.service.find_with_prefix(args.tokens, "author")
    //                 args.service.generate("user", &tokens, &data, args.options, args.metadata)
}
```

Read config, URLs and the current user only through `TokenEnvironment`.
Load entities before replacement (`TokenNode`, `TokenUser`: owner,
`processed` body text, cache tags; an unsaved entity has no cache tags).

## Types and tokens

| Type | Module | Tokens |
|---|---|---|
| `site` | system | name, slogan, mail, url, url-brief, login-url, base-url, base-path |
| `date` | system | short, medium, long, since, raw, custom:`<format>` |
| `node` | node | nid, uuid, vid, type, type-name, title, body, summary, langcode, published_status, url, edit-url, author(:…), created(:…), changed(:…) |
| `user` | user | uid, uuid, name, account-name, display-name, mail, url, edit-url, last-login(:…), created(:…); one-time-login-url and cancel-url only through the mail callback |
| `current-user` | user | the `user` tokens of the current user (context `user`) |

`[url:*]`, `[random:*]`, `[current-page:*]`, `[current-date:*]` come from the
contrib Token module: core leaves them as they are (or clears them).

## Quirks kept (PHP 12.0.0-rc1)

- `[date:*]` with date 0 or none uses the request time and max-age 0;
  `[user:last-login:short]` of a user who never logged in is therefore the
  request time.
- `since` uses `REQUEST_TIME` of the request, not `datetime.time`.
- `[node:summary]` throws a `TypeError` in PHP 12 when the teaser display
  has no `trim_length` (no `text_summary_or_trimmed` defaults): Rupal
  returns `TokenError::Php`.
- Date format entities add the cache tag `rendered`.
- `[user:uid]`, `url`, `edit-url` of the anonymous user: `not yet assigned`.

## Parity

`cargo test -p rupal-token --test token_corpus`: 1872/1872 cases equal
(golden data `tests/fixtures/token_corpus.json`, made by
`token_corpus.php`; see its header for the command).
