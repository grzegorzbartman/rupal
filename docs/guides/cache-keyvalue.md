# Cache storage, KeyValue, State, Lock, Queue, Flood, Logger

Crates: `rupal-cache` (module `storage`, feature `database`), `rupal-keyvalue`,
`rupal-logger`.
Drupal source: `core/lib/Drupal/Core/{Cache,KeyValueStore,State,Lock,Queue,Flood}`,
`core/modules/dblog/src/Logger/DbLog.php`, `core/lib/Drupal/Core/Logger/LogMessageParser.php`.

## Rules

- All SQL goes through `rupal-database` (builders or `{table}`/`[ident]`/`:name` SQL).
- Each table has the PHP schema. Change a schema only together with the PHP fixture
  (`crates/rupal-keyvalue/tests/fixtures/generate.php`).
- Tables are created on first use, like PHP: try, on error create the table, try again.
  Reads on a missing table return "nothing"; an error on an existing table goes to the caller.
- Services that need the request time take an `Arc<dyn rupal_kernel::TimeService>`
  (`ContextTime::new(clock)` in production, `ManualTime` in tests).
- Values are `serde_json::Value` at the trait level (traits are used as `dyn`). Use
  `KeyValueStoreExt::{get_as, set_as}` for typed values.

## API mapping

| Drupal (PHP) | Rupal |
|---|---|
| `CacheBackendInterface` | `rupal_cache::CacheBackend` (async trait) |
| `get($cid, $allow_invalid)` / `getMultiple(&$cids)` | `get(cid, allow_invalid)` / `get_multiple(&mut Vec<String>, ..)` (leaves the misses in the vector) |
| `set($cid, $data, $expire, $tags)` / `setMultiple($items)` | `set(cid, json, expire, &tags)` / `set_multiple(vec![(cid, CacheSet::new(data).expire(..).tags(..))])` |
| `delete*`, `invalidate*`, `garbageCollection()`, `removeBin()` | same names in snake case; `invalidate_all()` (removed in Drupal 12, Drupal 10 semantics) |
| `Cache::PERMANENT` | `CACHE_PERMANENT` (-1) |
| `DatabaseBackend` (`cache.backend.database`) | `DatabaseBackend::new(conn, checksum, "render", time, Some(DEFAULT_MAX_ROWS))` (table `cache_render`) |
| `DatabaseBackend::normalizeCid()` | `rupal_cache::storage::normalize_cid()` |
| `MemoryBackend` | `MemoryBackend::new(time)` (also a `TagInvalidator`) |
| `ChainedFastBackend` | `ChainedFastBackend::new(consistent, fast, vec![fast_as_invalidator], bin, time)`; call `reset()` per request |
| `DatabaseCacheTagsChecksum` (`cache_tags.invalidator.checksum`) | `DatabaseCacheTagsChecksum::new(conn)`: `CacheTagsChecksum` + `TagInvalidator`; `root_transaction_end(success)` |
| `CacheTagsInvalidator` (`cache_tags.invalidator`) | `CacheTagsInvalidator::new().add_invalidator(..).add_bin(..)`; `invalidate_tags`, `reset_checksums`, `purge` |
| `keyvalue` → `get($collection)` (`DatabaseStorage`) | `DatabaseStorage::new(conn, collection)`: `KeyValueStore` |
| `keyvalue.expirable` (`DatabaseStorageExpirable`) | `DatabaseStorageExpirable::new(conn, collection, time)`: `KeyValueStoreExpirable` |
| `KeyValueDatabaseExpirableFactory::garbageCollection()` | `DatabaseStorageExpirable::garbage_collection(&conn, time)` |
| `keyvalue.memory` | `MemoryStorage::new(collection)` |
| `state` | `State::new(Arc::new(DatabaseStorage::new(conn, State::COLLECTION)))` |
| `lock` (`DatabaseLockBackend`) | `DatabaseLockBackend::new(conn, time)`: `acquire(name, timeout)`, `lock_may_be_available`, `wait`, `release`, `release_all(None)` |
| `queue` → `get($name)` (`DatabaseQueue`) | `DatabaseQueue::new(conn, name, time)`: `create_item`, `claim_item(lease)`, `release_item(id)`, `delay_item(id, s)`, `delete_item(id)`, `number_of_items`, `delete_queue`, `garbage_collection` |
| `flood` (`Flood\DatabaseBackend`) | `DatabaseFlood::new(conn, time)`: `register(name, window, identifier)`, `is_allowed(..)`, `clear`, `clear_by_prefix`, `garbage_collection` |
| `logger.dblog` (`DbLog::log()`) | `DbLog::new(conn).log(RfcLogLevel::Error, msg, &placeholders, &LogMeta {..})`; `DbLog::install()` makes `watchdog` |
| `LogMessageParser::parseMessagePlaceholders()` | `rupal_logger::parse_message_placeholders()` |

Example:

```rust
let time: Arc<dyn TimeInterface> = Arc::new(ContextTime::new(Clock::System));
let checksum = Arc::new(DatabaseCacheTagsChecksum::new(conn.clone()));
let render = DatabaseBackend::new(conn.clone(), checksum.clone(), "render", time.clone(), Some(5000));
render.set("node:1", json!({"html": "..."}), CACHE_PERMANENT, &["node:1".into()]).await?;
let mut invalidator = CacheTagsInvalidator::new();
invalidator.add_invalidator(checksum);
invalidator.invalidate_tags(&["node:1".into()]).await?; // the item is now invalid

let state = State::new(Arc::new(DatabaseStorage::new(conn.clone(), State::COLLECTION)));
state.set("system.cron_last", json!(time.request_time())).await?;
```

## Data formats

| Column | Rupal writes | Rupal reads |
|---|---|---|
| `cache_<bin>.data` | string: raw, `serialized = 0`; other values: JSON, `serialized = 2` | `serialized = 1` (PHP data) is a miss |
| `key_value.value`, `key_value_expire.value` | JSON | JSON; PHP `serialize()` of scalars/arrays (fallback); PHP objects are an error |
| `queue.data` | JSON | JSON (same fallback) |
| `watchdog.variables` | PHP `serialize()` array (PHP admin pages read it) | - |

## Fixtures and pass rates

Fixtures: `crates/rupal-keyvalue/tests/fixtures/{mysql,mariadb,pgsql,sqlite}/runtime.json`,
made by `tests/fixtures/generate.sh` (run as root; copies `generate.php` to
`/home/dev/<site>/rupal-spikes/`). The PHP script uses a connection with prefix
`rupal_test_`, a fixed `TimeInterface` (also set as `datetime.time` for
`DatabaseQueue`), runs one operation sequence per class and records the results
and the final rows. The tables are dropped at the end.

| Test | MySQL 8.0 | MariaDB 10.11 | PostgreSQL 18 | SQLite |
|---|---|---|---|---|
| DDL of 8 tables = PHP `createTableSql()` (`fixtures_schema.rs`) | 8/8 | 8/8 | 8/8 | 8/8 |
| Parity: operation results (`parity.rs`) | 54/54 | 54/54 | 54/54 | 54/54 |
| Parity: final rows of the 8 tables | 8/8 | 8/8 | 8/8 | 8/8 |
| Cache backend checks (`rupal-cache/tests/database.rs`) | 9/9 | 9/9 | 9/9 | 9/9 |
| PHP `state` values of the reference site read (read only) | 12 values | 13 | 13 | - |

Plus unit tests (memory backend, tag sort, `normalize_cid`, lock names, uniqid form,
placeholders, `variables` bytes, decode fallback, chained fast backend with two
processes) and `rupal-keyvalue/tests/behavior.rs` (lock wait, 4 tasks claiming 20 queue
items, expirable default expire, State round trip, missing tables).

### Run the live tests

```sh
port() { su - dev -c "cd ~/$1 && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])'; }
export RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:$(port rupal-ref)/db
export RUPAL_TEST_MARIADB_URL=mysql://db:db@127.0.0.1:$(port rupal-ref-mariadb)/db
export RUPAL_TEST_PGSQL_URL=postgres://db:db@127.0.0.1:$(port rupal-ref-postgres)/db
cargo test -p rupal-keyvalue -p rupal-cache -- --nocapture
```

The tests use the prefixes `rupal_test_kv_` and `rupal_test_cache_` and drop their
tables. `php_state_values_are_readable` only reads the site's `key_value`.

### Accepted differences

- JSON instead of PHP `serialize()` in `cache_*`, `key_value*`, `queue`; the parity
  test compares decoded values and maps `serialized` 2 → 1.
- Lock IDs are random in both; rows are compared by owner. The lock backend reads
  `microtime()` through `TimeService::current_micro_time()` (PHP calls `microtime()`).
- `MemoryBackend::get_multiple()` returns items in the order of the requested IDs (PHP: in
  insertion order). `DatabaseBackend` returns them ordered by normalized cid like PHP.
- `DatabaseBackend::get_multiple()` ignores only "table missing" errors (PHP ignores all).
- Cache tags are sorted with PHP `sort()` rules for numeric strings; mixed numeric and
  non-numeric lists compare like PHP 8 only for the usual cases.

## Gaps (later tasks)

- No post-transaction callbacks in `rupal-database`: the code that commits a root
  transaction must call `DatabaseCacheTagsChecksum::root_transaction_end(true)`.
- `State` is not a `CacheCollector` (no persisted `state` cache item, no lock on writes).
- `ChainedFastBackend` and `DatabaseLockBackend` need explicit per-request calls
  (`reset()`, `release_all(None)`): no request lifecycle hooks yet.
- Done in other modules since: `VariationCache` (`rupal_cache::variation`, [render.md](render.md)),
  the entity `MemoryCache` (`rupal_entity::memory_cache`), `TempStore` on
  `key_value_expire` (`rupal_keyvalue`, [files-tempstore.md](files-tempstore.md)), the
  `cache_config` rows in PHP format (`rupal_config` cached storage).
- Not ported: `ApcuBackend`, `PhpBackend`, `NullBackend`, `MemoryCounterBackend`,
  `BackendChain`, `CacheFactory`/bin settings (`$settings['cache']`,
  per-bin `max_rows`), `CacheCollector`, `PersistentDatabaseLockBackend`,
  `QueueFactory`/reliable queue settings, the
  `KeyValueFactory` service with `keyvalue_default`/per-collection settings, the flood
  default identifier from the request, the dedicated dblog connection retry and the
  logger channel (`LoggerChannel`, other loggers such as syslog).
