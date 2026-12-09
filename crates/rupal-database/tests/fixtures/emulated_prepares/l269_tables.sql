CREATE TABLE {node} (
  "nid" int unsigned NOT NULL AUTO_INCREMENT,
  "vid" int unsigned DEFAULT NULL,
  "type" varchar(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "uuid" varchar(128) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "langcode" varchar(12) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  PRIMARY KEY ("nid"),
  UNIQUE KEY "node_field__uuid__value" ("uuid"),
  UNIQUE KEY "node__vid" ("vid"),
  KEY "node_field__type__target_id" ("type")
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
CREATE TABLE {node__field_tags} (
  "bundle" varchar(128) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL DEFAULT '',
  "deleted" tinyint NOT NULL DEFAULT '0',
  "entity_id" int unsigned NOT NULL,
  "revision_id" int unsigned NOT NULL,
  "langcode" varchar(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL DEFAULT '',
  "delta" int unsigned NOT NULL,
  "field_tags_target_id" int unsigned NOT NULL,
  PRIMARY KEY ("entity_id","deleted","delta","langcode"),
  KEY "bundle" ("bundle"),
  KEY "revision_id" ("revision_id"),
  KEY "field_tags_target_id" ("field_tags_target_id")
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
CREATE TABLE {taxonomy_term_data} (
  "tid" int unsigned NOT NULL AUTO_INCREMENT,
  "revision_id" int unsigned DEFAULT NULL,
  "vid" varchar(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "uuid" varchar(128) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "langcode" varchar(12) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  PRIMARY KEY ("tid"),
  UNIQUE KEY "taxonomy_term_field__uuid__value" ("uuid"),
  UNIQUE KEY "taxonomy_term__revision_id" ("revision_id"),
  KEY "taxonomy_term_field__vid__target_id" ("vid")
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
CREATE TABLE {taxonomy_term_field_data} (
  "tid" int unsigned NOT NULL,
  "revision_id" int unsigned NOT NULL,
  "vid" varchar(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "langcode" varchar(12) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "status" tinyint NOT NULL,
  "name" varchar(255) NOT NULL,
  "weight" int NOT NULL,
  "default_langcode" tinyint NOT NULL,
  PRIMARY KEY ("tid","langcode"),
  KEY "taxonomy_term__id__default_langcode__langcode" ("tid","default_langcode","langcode"),
  KEY "taxonomy_term__revision_id" ("revision_id"),
  KEY "taxonomy_term_field__name" ("name"(191)),
  KEY "taxonomy_term__status_vid" ("status","vid","tid"),
  KEY "taxonomy_term__tree" ("vid","weight","name"(191)),
  KEY "taxonomy_term__vid_name" ("vid","name"(191))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
CREATE TABLE {node_field_data} (
  "nid" int unsigned NOT NULL,
  "vid" int unsigned NOT NULL,
  "type" varchar(32) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "langcode" varchar(12) CHARACTER SET ascii COLLATE ascii_general_ci NOT NULL,
  "status" tinyint NOT NULL,
  "uid" int unsigned NOT NULL,
  "title" varchar(255) NOT NULL,
  "created" int NOT NULL,
  "changed" int NOT NULL,
  "promote" tinyint NOT NULL,
  "sticky" tinyint NOT NULL,
  "default_langcode" tinyint NOT NULL,
  PRIMARY KEY ("nid","langcode"),
  KEY "node__id__default_langcode__langcode" ("nid","default_langcode","langcode"),
  KEY "node__vid" ("vid"),
  KEY "node_field__type__target_id" ("type"),
  KEY "node_field__uid__target_id" ("uid"),
  KEY "node_field__created" ("created"),
  KEY "node_field__changed" ("changed"),
  KEY "node__status_type" ("status","type","nid"),
  KEY "node__frontpage" ("promote","status","sticky","created"),
  KEY "node__title_type" ("title"(191),"type"(4))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
INSERT INTO {node} ("nid", "vid", "type", "uuid", "langcode") VALUES (1, 2, 'article', 'u1', 'en'), (2, 3, 'article', 'u2', 'en'), (3, 4, 'article', 'u3', 'en'), (4, 5, 'article', 'u4', 'en'), (5, 6, 'article', 'u5', 'en'), (6, 7, 'article', 'u6', 'en'), (7, 8, 'page', 'u7', 'en'), (8, 9, 'page', 'u8', 'en');
INSERT INTO {node__field_tags} ("entity_id", "delta", "field_tags_target_id", "bundle", "deleted", "langcode", "revision_id") VALUES (1, 0, 1, 'article', 0, 'en', 2), (1, 1, 2, 'article', 0, 'en', 2), (2, 0, 3, 'article', 0, 'en', 3), (4, 0, 1, 'article', 0, 'en', 5), (4, 1, 4, 'article', 0, 'en', 5), (4, 2, 5, 'article', 0, 'en', 5), (5, 0, 2, 'article', 0, 'en', 6), (6, 0, 1, 'article', 0, 'en', 7);
INSERT INTO {taxonomy_term_data} ("tid", "revision_id", "vid", "uuid", "langcode") VALUES (1, 1, 'tags', 't1', 'en'), (2, 2, 'tags', 't2', 'en'), (3, 3, 'tags', 't3', 'en'), (4, 4, 'tags', 't4', 'en'), (5, 5, 'tags', 't5', 'en');
INSERT INTO {taxonomy_term_field_data} ("tid", "revision_id", "vid", "langcode", "status", "name", "weight", "default_langcode") VALUES (1, 1, 'tags', 'en', 1, 'Rust', 0, 1), (2, 2, 'tags', 'en', 1, 'PHP', 0, 1), (3, 3, 'tags', 'en', 1, 'Drupal', 0, 1), (4, 4, 'tags', 'en', 1, 'Cargo', 0, 1), (5, 5, 'tags', 'en', 0, 'Hidden', 0, 1);
INSERT INTO {node_field_data} ("nid", "vid", "type", "langcode", "status", "uid", "title", "created", "changed", "promote", "sticky", "default_langcode") VALUES (1, 2, 'article', 'en', 1, 1, 'a1', 0, 0, 1, 0, 1), (2, 3, 'article', 'en', 1, 1, 'a2', 0, 0, 1, 0, 1), (3, 4, 'article', 'en', 1, 1, 'a3', 0, 0, 1, 0, 1), (4, 5, 'article', 'en', 1, 1, 'a4', 0, 0, 1, 0, 1), (5, 6, 'article', 'en', 1, 1, 'a5', 0, 0, 1, 0, 1), (6, 7, 'article', 'en', 0, 1, 'a6', 0, 0, 1, 0, 1), (7, 8, 'page', 'en', 1, 1, 'p7', 0, 0, 1, 0, 1), (8, 9, 'page', 'en', 1, 1, 'p8', 0, 0, 1, 0, 1);
ANALYZE TABLE {node}, {node__field_tags}, {taxonomy_term_data}, {taxonomy_term_field_data}, {node_field_data}
