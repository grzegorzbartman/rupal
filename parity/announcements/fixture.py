#!/usr/bin/env python3
"""The fixture feed of the /admin/announcements_feed page parity
(scripts/parity-html-admin.sh, parity/scenarios-html-admin-full/
080-announcements.yml).

PHP's AnnounceFetcher::fetch() reads `key_value_expire` (`announcements_feed`
/ `announcements`) before it fetches https://www.drupal.org/announcements.json:
with this row both sites show the same feed and none of them goes to the
network. The value is what fetch() stores: the decoded items of
modules/announcements_feed/tests/fixtures/feed.json that pass validateUrl()
and isRelevantItem() on Drupal 12, with their array_filter() keys, in PHP
serialize() format.

  fixture.py insert   SQL that replaces the row (expire: 2038-01-19, the largest of the int column)
  fixture.py delete   SQL that deletes it
"""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
FEED = os.path.join(HERE, '..', '..', 'modules', 'announcements_feed', 'tests', 'fixtures', 'feed.json')
# The items of the feed that Drupal 12.0.0-rc1 keeps (keys of array_filter()).
KEPT = [0, 1, 4, 5]
EXPIRE = 2147483000


def ser(v):
    if v is None:
        return 'N;'
    if isinstance(v, bool):
        return f'b:{int(v)};'
    if isinstance(v, int):
        return f'i:{v};'
    if isinstance(v, str):
        return f's:{len(v.encode())}:"{v}";'
    if isinstance(v, list):
        v = dict(enumerate(v))
    if isinstance(v, dict):
        body = ''.join(ser(k) + ser(x) for k, x in v.items())
        return f'a:{len(v)}:{{{body}}}'
    raise TypeError(type(v))


def main():
    where = "collection = 'announcements_feed' AND name = 'announcements'"
    if sys.argv[1:] == ['delete']:
        print(f'DELETE FROM key_value_expire WHERE {where};')
        return
    items = json.load(open(FEED, encoding='utf-8'))['items']
    value = ser({k: items[k] for k in KEPT}).replace('\\', '\\\\').replace("'", "\\'")
    print(f'DELETE FROM key_value_expire WHERE {where};')
    print("INSERT INTO key_value_expire (collection, name, value, expire) VALUES "
          f"('announcements_feed', 'announcements', '{value}', {EXPIRE});")


if __name__ == '__main__':
    main()
