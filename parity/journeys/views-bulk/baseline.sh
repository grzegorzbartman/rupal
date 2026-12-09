#!/usr/bin/env bash
# Row counts of the tables the bulk journey can touch (compare before and after).
set -euo pipefail
su - dev -c "cd ~/rupal-ref && ddev mysql -N -e \"
SELECT 'node', COUNT(*) FROM node UNION ALL
SELECT 'node_field_data', COUNT(*) FROM node_field_data UNION ALL
SELECT 'node_field_revision', COUNT(*) FROM node_field_revision UNION ALL
SELECT 'node_revision', COUNT(*) FROM node_revision UNION ALL
SELECT 'node_access', COUNT(*) FROM node_access UNION ALL
SELECT 'path_alias', COUNT(*) FROM path_alias UNION ALL
SELECT 'taxonomy_index', COUNT(*) FROM taxonomy_index UNION ALL
SELECT 'key_value_expire', COUNT(*) FROM key_value_expire UNION ALL
SELECT 'key_value', COUNT(*) FROM key_value UNION ALL
SELECT 'sessions', COUNT(*) FROM sessions UNION ALL
SELECT 'cachetags', COUNT(*) FROM cachetags UNION ALL
SELECT 'watchdog max wid', MAX(wid) FROM watchdog UNION ALL
SELECT 'cache rupal rows', (SELECT COUNT(*) FROM cache_page WHERE serialized = 2) + (SELECT COUNT(*) FROM cache_render WHERE cid LIKE 'rupal:%') + (SELECT COUNT(*) FROM cache_dynamic_page_cache WHERE cid LIKE 'rupal:%') UNION ALL
SELECT 'semaphore', COUNT(*) FROM semaphore
\""
