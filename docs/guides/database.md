# Database API and Schema API

Crate: `rupal-database` (sqlx 0.9, tokio).
Drupal source: `core/lib/Drupal/Core/Database/**`, drivers in
`core/modules/{mysql,pgsql,sqlite}/src/Driver/Database/**`, value objects in
`Database/SchemaDefinition`.
Which tables and values Rupal writes in PHP format, in Rust format or not at all:
[data-formats.md](data-formats.md).

## Rules

- Build queries with the builders. Write raw SQL only with `{table}` braces, `[ident]`
  quotes and `:name` placeholders, like Drupal. Never put values into SQL text.
- The SQL text of each builder must stay equal to PHP. Add a case to
  `tests/fixtures/generate.php` for each new builder feature, regenerate the fixtures,
  then write the Rust code (TDD with the fixture).
- PostgreSQL gets untyped quoted literals like PHP: `"1"` works for an
  integer column, as in PHP; blob fields must be `Value::Bytes` (the builders convert them).
- Use `escape_like()` for user text in `LIKE` conditions.

## API mapping

| Drupal (PHP) | Rupal |
|---|---|
| `Database::getConnection()` | `Connection::connect(url, ConnectionOptions { prefix, .. })` |
| `$connection->driver()` | `conn.driver()` -> `Driver::{MySql, PgSql, Sqlite}` |
| `$connection->query($sql, $args)` | `conn.query(sql, &args).await` (no rows), `conn.fetch_all(..)`, `conn.fetch_field(..)` |
| `$connection->select('node', 'n')` | `conn.select("node", Some("n"))` -> `Select` |
| `->fields('n', ['nid'])`, `->fields('n')` | `.fields("n", &["nid"])`, `.fields("n", &[])` (`n.*`) |
| `->addField('n', 'title', 't')` | `.add_field("n", "title", Some("t"))` (returns the alias) |
| `->addExpression('COUNT(*)', 'c', $args)` | `.add_expression("COUNT(*)", Some("c"), args)` |
| `->join()/innerJoin()/leftJoin()` | `.inner_join(table, alias, on, args)`, `.left_join(..)`, `.add_join(..)` (`%alias` works) |
| `->condition($f, $v, $op)` | `.condition(f, v, op)`; lists: `CondValue::list([1, 2])`; subquery: `Select` |
| `->isNull()`, `->isNotNull()`, `->exists()`, `->notExists()` | same names in snake case |
| `->where($snippet, $args)` / `->having(..)` / `->havingCondition(..)` | `.where_(..)`, `.having(..)`, `.having_condition(..)` |
| `orConditionGroup()`, `andConditionGroup()` | `Condition::or()`, `Condition::and()`, `.with(..)`, `.with_group(..)`, then `.condition_group(group)` |
| `->groupBy()`, `->orderBy()`, `->range()`, `->distinct()` | `.group_by()`, `.order_by(f, "DESC")`, `.range(start, len)`, `.distinct()` |
| `->union($q, 'ALL')`, `->countQuery()`, `->forUpdate()` | `.union(q, "ALL")`, `.count_query()`, `.for_update()` |
| `->addTag()`, `->hasTag()`, `->addMetaData()` | `.add_tag()`, `.has_tag()`, `.add_meta_data()` (string values) |
| `->comment()` | `.comment()` (`/* ... */` prefix, `*` and `;` filtered) |
| `(string) $query`, `$query->arguments()` | `query.to_sql()` -> `(String, Args)` |
| `$query->execute()` | `conn.execute_select(&q)`, `execute_insert`, `execute_update`, `execute_delete`, `execute_merge`, `execute_upsert`, `execute_truncate` |
| `insert()->fields([...])->values([...])->from($select)->useDefaults()` | `Insert::set(pairs)`, `.fields(&[..])`, `.values(vec![..])`, `.values_named(..)`, `.from_query(select)`, `.use_defaults(..)` |
| `update()->fields()->expression()` | `Update::fields(pairs)`, `.expression(f, sql, args)`, `.expression_query(f, select)` |
| `merge()->key()->keys()->fields()->insertFields()->updateFields()->expression()` | `Merge` with the same methods; result `MergeStatus::{Insert, Update}` |
| `upsert()->key()->fields()->values()` | `Upsert`; composite key `key(['a', 'b'])` → `.keys(&["a", "b"])` |
| `$connection->escapeLike()`, `escapeField()`, `escapeTable()`, `escapeAlias()` | `escape_like()`, `escape_field()`, `escape_table()`, `escape_alias()` |
| `prefixTables()`, `quoteIdentifiers()` | `Prefix::prefix_tables()`, `driver::quote_identifiers()`, both in `driver::preprocess()` |
| `$connection->startTransaction()` | `let tx = conn.start_transaction(None).await?; ...; tx.commit(&conn).await?` or `tx.rollback(&conn).await?` |
| `hook_query_alter()`, `hook_query_TAG_alter()` | hook point: `QueryAlter` trait, `conn.set_query_alter(..)`; called for tagged selects with hooks `query`, `query_<tag>` |
| `Schema::createTable()`, `createTableFromDefinition()` | `conn.create_table(name, &TableSpec)`, `conn.create_table_from_definition(&Table)` |
| `SchemaDefinition\Column::int(..)`, `Table`, `PrimaryKey`, `UniqueKey`, `Index`, `KeyColumn` | `schema::Column::int(..)`, `Table::new(..).column(..).primary_key(..).unique_key(..).index(..)`, `KeyColumn::prefix(name, len)` |
| `Table::toArray()` | `Table::to_spec()` -> `TableSpec` (the `hook_schema()` array form) |
| `tableExists`, `fieldExists`, `indexExists`, `addField`, `dropField`, `addIndex`, `dropIndex`, `dropTable` | same names on `Connection` (async) |
| `createTableSql()` (protected) | `schema::create_table_sql(driver, &prefix, name, &spec)` |

Example:

```rust
let conn = Connection::connect("mysql://db:db@127.0.0.1:3306/db", ConnectionOptions::default()).await?;
let mut q = conn.select("node_field_data", Some("n"));
q.fields("n", &["nid", "title"])
    .condition("n.status", 1, "=")
    .condition_group(Condition::or().with("n.type", "page", "=").with("n.uid", 1, ">"))
    .order_by("n.created", "DESC")
    .range(0, 10)
    .add_tag("node_access");
for row in conn.execute_select(&q).await? {
    let nid = row.get_i64("nid");
}
```

## Driver differences (all reproduced from PHP)

| Topic | MySQL/MariaDB | PostgreSQL | SQLite |
|---|---|---|---|
| Identifier quote | `"` (`sql_mode = 'ANSI,TRADITIONAL'` on connect) | `"` | `"` |
| Values | quoted into the SQL text, text protocol (PDO emulated prepares) | quoted into the SQL text, simple query protocol (PDO emulated prepares) | bound (PHP too) |
| Prefix `pfx_` | `"pfx_node"` | `"pfx_node"` | attached database: `"pfx_"."node"` (file `<db>-pfx_`) |
| `orderBy` | `ASC`/`DESC` | `ASC NULLS FIRST`/`DESC NULLS LAST` | `ASC`/`DESC` |
| `LIKE` | `LIKE :p ESCAPE '\\'` | `"f"::text ILIKE :p` (no `ESCAPE`) | `LIKE :p ESCAPE '\'` |
| `like` (lower case) | `LIKE ... ESCAPE '\\'` | same (driver map is case sensitive) | `ESCAPE '\\'`: SQLite fails ("ESCAPE expression must be a single character"), also in PHP |
| `forUpdate()` | `FOR UPDATE` | `FOR UPDATE` | ignored |
| Insert | multi-row `VALUES (...), (...)` | multi-row + `RETURNING <serial>` (table information) | `VALUES (?, ?)` executed once per row in a transaction; no `default` fields in the list |
| Truncate | `TRUNCATE`, in a transaction `DELETE FROM` | `TRUNCATE` | `DELETE FROM` |
| Upsert | `INSERT ... ON DUPLICATE KEY UPDATE f = VALUES(f)`, key only: `INSERT IGNORE` | `ON CONFLICT (key) DO UPDATE SET f = EXCLUDED.f` / `DO NOTHING` | same as PostgreSQL |
| Merge | `SELECT 1`, then `INSERT` or `UPDATE` | native `MERGE ... RETURNING merge_action()` unless a serial field is in the insert fields | like MySQL |
| Last insert ID | `LAST_INSERT_ID` | `RETURNING` value | `last_insert_rowid()` |
| Schema types | `INT unsigned`, `TINYTEXT`, `LONGBLOB`, `VARCHAR ... CHARACTER SET ascii` | unsigned -> `CHECK (x >= 0)`, small unsigned -> `int`, int unsigned -> `bigint`; `bytea`; `serial`/`bigserial` | `INTEGER`, `NUMERIC` with scale -> `FLOAT`; `binary: false` -> `COLLATE NOCASE_UTF8` |
| Index prefix length | `"a" (191)`; long strings shortened to 191 | `substr(a, 1, 100)` | ignored |
| Key names | `UNIQUE KEY "b_c"`, `INDEX "a_idx"` | `table__b_c__key`, `table__a_idx__idx`, hashed if > 63 chars | `"main"."table_a_idx"` |

## PostgreSQL: statements as text with quoted values

Drupal's pgsql driver also sets `PDO::ATTR_EMULATE_PREPARES`. rupal-database does the same for
every PostgreSQL statement: `to_positional()` (`$n`) → `placeholder::interpolate_positional_pgsql()`
→ `sqlx::raw_sql()` (simple query protocol).

- Quoting (`placeholder::quote_pgsql`, PDO pgsql's quoter, golden `pdo_sent_pgsql.json`):
  `NULL`; ints and floats as `'1'`, `'1.0E+15'` (untyped: the server types them from the
  context); `Value::Str` with only `'` doubled (`standard_conforming_strings` on; a NUL byte is
  an error); `Value::Bytes` (blob fields, PDO `PARAM_LOB`) as `'\x<hex>'`.
- Lexer (`placeholder::lex` for `PgSql`): `'...'` without backslash escapes, `E'...'` with
  them, `"..."`, `/* */`, `--` comments, `$tag$...$tag$`, `::` casts, `$n` placeholders.
- On connect: `SET standard_conforming_strings = on; SET bytea_output = 'hex'` (Drupal's
  installer sets the database default `bytea_output` to `escape`; sqlx decodes text-format
  `bytea` only in hex). Refused: statements that name `standard_conforming_strings` or
  `client_encoding`.
- Values come back in the text format: an expression of a quoted value is text
  (`SELECT :x` → `Value::Str`); integer, float, bool, bytea columns keep their types.
- `interpolate_pgsql(sql, &args)` gives the text that PDO sends.

Tests: `tests/emulated_prepares_pgsql.rs` (PDO golden, rows equal PHP's, 2000 random value sets
round-tripped with the server as the oracle, lexer proof, the settings guard). Live parts:

```sh
docker exec ddev-rupal-ref-postgres-db psql -U db -d db -c 'CREATE DATABASE fix_emu'
RUPAL_EMU_PGSQL_URL=postgres://db:db@127.0.0.1:<port>/fix_emu \
  cargo test -p rupal-database --test emulated_prepares_pgsql
# afterwards: DROP DATABASE fix_emu
```

## MySQL/MariaDB: statements as text with quoted values

Drupal's MySQL driver uses `PDO::ATTR_EMULATE_PREPARES`: the server gets the SQL text with
quoted literals. A server-side prepared statement can get another plan, and a query without a
full `ORDER BY` then returns its rows in another order. rupal-database does
what PDO does, for every MySQL/MariaDB statement:

- `to_positional()` → `placeholder::interpolate_positional_mysql()` → `sqlx::raw_sql()`.
  Callers still pass `:name` placeholders and `Args`; never build SQL text with values yourself.
- Quoting (`placeholder::quote_mysql`, PDO `PARAM_STR`): `NULL`; `Value::Int(1)` → `'1'`;
  `Value::Float` → `'<(string)$float>'` (precision 14, `rupal_php_compat::float_to_string`);
  `Value::Str` → `mysql_real_escape_string()` (`\0 \n \r \\ \' \" \Z`) in `'...'`;
  `Value::Bytes` → like text if UTF-8, else `X'..'`.
- `placeholder::interpolate_mysql(sql, &args)` gives the text that PDO sends (debugging, goldens).
- Refused: statements that name `NO_BACKSLASH_ESCAPES` (the escapes would be unsafe) and
  statements that name `sql_mode` and have placeholders. `sql_mode` is set on connect.
- Values come back by text protocol, as text for expressions (`SELECT :x` → `Value::Str("1")`);
  `Row::get_i64()` parses numeric text. Integer, float, blob columns keep their types.
- `LIMIT`/`OFFSET` must stay in the SQL text (`range()` does this): `LIMIT '5'` is a syntax
  error, in PHP too.
- Cost: about 50-70 µs more per statement than a cached prepared statement (server parse),
  measured.

Tests: `tests/emulated_prepares.rs` (PDO golden `fixtures/emulated_prepares/pdo_sent.json`, the
join order on `fixtures/emulated_prepares/l269_tables.sql`, 2000 random value pairs round-tripped
per server, lexer proof, `NO_BACKSLASH_ESCAPES` guard). The live parts need a scratch database:

```sh
docker exec ddev-rupal-ref-db mysql -uroot -proot -e "CREATE DATABASE IF NOT EXISTS emu_test"
docker exec ddev-rupal-ref-mariadb-db mysql -uroot -proot -e "CREATE DATABASE IF NOT EXISTS emu_test"
RUPAL_EMU_MYSQL_URL=mysql://root:root@127.0.0.1:<port>/emu_test \
RUPAL_EMU_MARIADB_URL=mysql://root:root@127.0.0.1:<mariadb port>/emu_test \
  cargo test -p rupal-database --test emulated_prepares
# latency: cargo test --release ... bench_latency -- --ignored --nocapture (needs a `config` copy)
# afterwards: DROP DATABASE emu_test on both servers
```

## Fixtures and pass rates

Fixtures: `crates/rupal-database/tests/fixtures/{mysql,mariadb,pgsql,sqlite}/fixtures.json`,
made by `tests/fixtures/generate.php` (run `tests/fixtures/generate.sh` as root; it copies the
script to `/home/dev/<site>/rupal-spikes/`). Versions: MySQL 8.0.46, MariaDB 10.11.19,
PostgreSQL 18.7, SQLite 3.46.1 (PHP PDO in the DDEV web container).

| Test (no database) | MySQL | MariaDB | PostgreSQL | SQLite |
|---|---|---|---|---|
| Query cases (`(string)`, final SQL, arguments, executed statements) | 76/76 | 76/76 | 76/76 | 76/76 |
| `createTableSql()` (raw, final, prefixed, executed) | 3/3 | 3/3 | 3/3 | 3/3 |
| Schema op DDL (`addField` x2, `addIndex` x2) | 4/4 | 4/4 | 4/4 | 4/4 |
| Escaping (8 identifiers, 5 LIKE strings, 3 prefix cases) | pass | - | pass | pass |

Live tests (`tests/live.rs`): the same 76-case sequence as PHP runs on a real database; result
rows, merge status, final table contents (4 tables), column introspection of the 3 schema
tables, 17 schema operation results, nested savepoints (commit, rollback, drop-commits),
a prefixed connection, and (not SQLite) a read of the PHP site's `users_field_data` and `config`.

| Database | Live checks (2026-12-02) |
|---|---|
| MySQL 8.0 (`~/rupal-ref`) | 103/103 |
| MariaDB 10.11 (`~/rupal-ref-mariadb`) | 103/103 |
| PostgreSQL 18 (`~/rupal-ref-postgres`) | 103/103 |
| SQLite (temp file) | 101/101 |

### Run the live tests

SQLite always runs. Set the URLs for the others (port from `ddev describe -j`,
`raw.dbinfo.published_port`; credentials `db`/`db`/`db`):

```sh
port() { su - dev -c "cd ~/$1 && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])'; }
export RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:$(port rupal-ref)/db
export RUPAL_TEST_MARIADB_URL=mysql://db:db@127.0.0.1:$(port rupal-ref-mariadb)/db
export RUPAL_TEST_PGSQL_URL=postgres://db:db@127.0.0.1:$(port rupal-ref-postgres)/db
CARGO_TARGET_DIR=<checkout>/target-db cargo test -p rupal-database --test live -- --nocapture
```

The tests create and drop only `rupal_test_*` tables (and read `users_field_data`, `config`).

### Accepted differences

- PHP logs PostgreSQL arguments as strings (`"1"`); the fixture test compares argument text.
- PostgreSQL `RETURNING <serial>` needs the table information (Drupal
  `queryTableInformation()`); the connection reads it from `information_schema` and caches it.
  The fixture test sets it with `Insert::returning()`.
- Internal introspection queries differ (only the DDL is compared): MySQL `tableExists()`
  numbers its placeholders with the Schema object's counter; SQLite `fieldExists()` runs one
  `PRAGMA table_xinfo` instead of Drupal's `introspectSchema()`.
- SQLite `dropField()`: Drupal rebuilds the table (`alterTable()`); Rupal drops the indexes
  that use the column, runs `ALTER TABLE ... DROP COLUMN` (SQLite >= 3.35) and recreates
  the indexes without the column. The resulting schema is equal (live check `introspect_after`).
- MySQL comment truncation (`Unicode::truncate`) is approximated (word-safe, `…`); fixtures
  only have short comments.
- Floats in `DEFAULT` print like PHP for usual values (`0.5`, `7`), not for all values.
- `Row` keeps duplicate column names; `Row::get()` and `Row::to_assoc()` use the last one like
  PDO `FETCH_ASSOC`.

## Gaps (later tasks)

- Query alter hooks: only the hook point (`QueryAlter`); the hook registry (rupal-hook) must
  implement it. `node_access` and `term_access` tag handling come with their modules.
- Extenders: `PagerSelectExtender`, `TableSortExtender`, `extend()`.
- Entity query is in rupal-entity (`rupal_entity::query`), not in this crate.
- Replicas (`target => replica`), `ReplicaKillSwitch`, multiple connection keys
  (`Database::getConnection($target, $key)`), `settings.php` connection info.
- Query logging (`Database::startLog()`), statement events, `queryRange()`, `queryTemporary()`,
  fetch modes (`fetchAllKeyed`, `fetchCol`, `fetchAllAssoc`), `:name[]` expansion in
  `Connection::query()` (helper `placeholder::expand_list` exists).
- Schema: `changeField`, `renameTable`, `addPrimaryKey`, `dropPrimaryKey`, `addUniqueKey`,
  `dropUniqueKey`, `findTables`, `introspectIndexSchema`, foreign keys, generated columns,
  `dbSpecificExtra`, SQLite `addField` that needs a table rebuild (NOT NULL without default, new keys),
  `initial_from_field` is ported but not fixture-tested.
- SQLite user functions that Drupal registers (`if`, `greatest`, `least`, `concat`,
  `substring`, `substring_index`, `rand`, `regexp`, `glob`, `md5`, ...): sqlx 0.9 has no safe API
  to register SQL functions. `NOCASE_UTF8` is registered (lower-case compare; Drupal uses
  `Unicode::strcasecmp`).
- PostgreSQL: `NUMERIC` columns do not decode (cast to text); the `mimic_implicit_commit` savepoints that Drupal puts
  around statements inside transactions are not ported.
- Transactions: Drupal commits a transaction object in its destructor. Rupal cannot run SQL in
  `Drop`; a dropped `Transaction` is released before the next statement of its scope or at the
  end of the scope. Call `commit()` or `rollback()`.
- `addMetaData()` stores strings only (Drupal stores objects such as the account).

## Transactions and requests (`DatabaseScope`)

PHP has one connection per request; `rupal serve` shares one `Connection` (one pool). The
transaction state belongs to a `DatabaseScope` (a `tokio::task_local!`), not to the connection:

```rust
// rupal-http does this for every request (drupal_kernel_layer):
let scope = DatabaseScope::new();
let response = Arc::clone(&scope).run(handle(request)).await;
scope.query_count(); // statements of this request
```

- Inside a scope, `start_transaction()` pins one pool connection for this scope only; other
  scopes (requests) keep using the pool. Without a transaction a statement takes no lock.
- Outside any scope (CLI, installer, tests) the connection's default state is used, shared by
  all such code: wrap concurrent tasks that open transactions in their own scope.
- `run()` completes: dropped `Transaction` objects are released and open levels committed
  (PHP 12 `Transaction::__destruct()`, `commitAllOnShutdown()`). The scope's future is dropped
  (request cancelled): the pinned connection is closed, the server rolls back.
- A task spawned with `tokio::spawn` inside a scope does not inherit it.
- Test: `tests/concurrent_transactions.rs` (two requests, rollback of one keeps the other's
  row; two isolated transactions; cancel = rollback; on SQLite, MySQL, MariaDB, PostgreSQL).

Query counts: `RUPAL_QUERY_LOG=1 rupal serve ...` prints `rupal-query-log: GET /node/1 200
queries=58` per request to stderr; `RUPAL_QUERY_LOG=sql` also prints each statement with its
arguments (`DatabaseScope::with_statement_log()`). Use it to compare with PHP (MySQL
`Questions` around one request) without the noise of other clients of the database.

## What rupal-entity had to change (done)

This list was the migration plan of spike S3. It is done: `crates/rupal-entity` depends on
rupal-database and has no direct sqlx dependency. The steps were:

1. Remove the `sqlx` 0.8 dependency; take a `rupal_database::Connection`.
2. Replace hand-written SQL with builders: loads with `Select` (`condition("nid", ids, "IN")`),
   saves with `Insert`/`Update`, `taxonomy_index`/`file_usage` with `Insert`/`Merge`,
   cache tag invalidation with `Merge`/`Upsert` (`cachetags`).
3. Remove `ident()` (use `escape_field()`/`escape_table()` and `{table}`), `get_int()`/`get_str()`
   (`Row` decodes MySQL `INT UNSIGNED`/`TINYINT` to `Value::Int` by column type).
4. Use `conn.start_transaction()` for the save (hooks in the same transaction).
5. Table names with `{}` so prefixes work; `dedicated_table_name()` keeps its prefix argument
   for the 48-character limit only.
6. Run the S3 live test on PostgreSQL and SQLite too (the builders make it driver neutral).
