# Image journey

The user picture on `/user/1` and the `image.style_public` route, on the PHP reference site and on
`rupal serve` (shared reference database). Run as root from this folder, with `rupal serve` on the
reference database (`RUPAL_HASH_SALT` as in `parity/journeys/file`) and `rupal-parity` built:

```sh
CARGO_TARGET_DIR=<target> ./run.sh <out dir> http://127.0.0.1:8281
```

| File | Does |
|---|---|
| `picture.php` | `drush php:script` helper (`IMG_MODE`): `setup` (img-picture.png as user 1's picture, a permanent File), `urls` (the thumbnail URLs of the picture and of a missing source), `remove` (picture removed, File deleted with the entity API) |
| `route.py` | anonymous: no `itok`, wrong `itok` (404 page, nothing written), missing source (404 text), 4 concurrent first requests |
| `journey.py` | admin (cookie in `sessions.txt` first, logout in `finally`): /user/1, the picture's derivative (first request generates it, second is the file) |
| `run.sh` | baseline counts and files listing, setup, both sides (route.py, a held lock: 503, journey.py; the derivative deleted by exact path between steps), /user/1 through the rupal-parity harness, cleanup in a trap (picture, File, derivative, admin's row, Rupal's cache rows, own watchdog rows), counts and listing after |

Results (2026-12-02): /user/1 with the picture "No differences" (harness); 404 pages for a
missing/wrong `itok` equal; missing source equal; held lock 503 + `Retry-After: 3` on both
(PHP's body has the verbose backtrace of the reference site); derivative `image/avif` 100×80,
PHP 2013 bytes, Rupal 1857 bytes. The concurrent statuses depend on timing (PHP: one 200 from
Drupal, the others from nginx, one of them an empty file; Rupal: 200 and 503s).

Re-run 2026-12-06 (`drupal-themes` build): `/user/1` "No differences"; statuses equal
(no/wrong `itok` 404, missing source 404, locked 503 + `Retry-After`, derivative 200 twice);
headers: the served derivative has no `Accept-Ranges` on Rupal, the second wrong-`itok` 404 is a
dynamic page cache HIT on PHP only; derivative PHP 2013, Rupal 1857 bytes.

Run 2026-12-06 after the fixes (`drupal-themes` build, `rupal serve` on port 8463): `/user/1` "No
differences"; statuses equal (as above); the headers of `route.json` and `result.json` equal but
the derivative's `Content-Length` (2013 and 1857 bytes): the served derivative has
`Accept-Ranges: bytes` (Rupal's static files answer like nginx: `Accept-Ranges` on the whole
file, one byte range as a 206, 416 when no range is left; several ranges get the whole file,
nginx a `multipart/byteranges` 206), and the second wrong-`itok` 404 is a dynamic page cache
`HIT` on both (the main request keeps the `system.404` sub-request's `HIT`,
`rupal_page_cache::dynamic::controller_exception_header()`). Concurrent statuses: PHP 200, 200,
503, 503; Rupal 200, 503, 503, 503 (timing, see above).
