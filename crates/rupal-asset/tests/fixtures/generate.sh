#!/usr/bin/env bash
# Regenerate the golden fixtures of rupal-asset with PHP Drupal 12.0.0-rc1.
# Run as root on the host. The DDEV reference site must run (scripts/env-up.sh).
# The worktree is not mounted in the container: copy the script to the DDEV project.
#
# Inputs (in this folder):
#   pages.json         ajaxPageState.libraries of real pages (fetch_pages.py, logs in as admin/admin)
# Outputs (in this folder):
#   libraries.json.gz  getLibraryByName() of every library, active theme default_admin, stark and
#                      "synthetic" (synthetic-theme.info.yml on stark, base theme default_admin)
#   parse.json.gz      buildByExtension() of every core/**/*.libraries.yml (also disabled and test modules),
#                      and asset.resolver over all of them (single and random sets)
#   resolve.json.gz    asset.resolver CSS/JS lists (aggregation off) for page, single and random sets
#   web/               the *.libraries.yml and *.info.yml files and the component folders (*.component.yml,
#                      empty *.css/*.js) that the Rust tests read, at their path below the web root
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work=/home/dev/rupal-ref/rupal-spikes/asset
if [ "${1:-}" = "--fetch-pages" ]; then
  python3 -I "$here/fetch_pages.py" "$here/pages.json"
fi
rm -rf "$work"; mkdir -p "$work"; cp "$here/generate.php" "$here/pages.json" "$here/synthetic-theme.info.yml" "$work/"
chown -R dev:dev /home/dev/rupal-ref/rupal-spikes
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/asset/generate.php -- libraries /var/www/html/rupal-spikes/asset/libraries.json"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/asset/generate.php -- resolve /var/www/html/rupal-spikes/asset/resolve.json /var/www/html/rupal-spikes/asset/pages.json 7"
su - dev -c "cd ~/rupal-ref && ddev drush php:script rupal-spikes/asset/generate.php -- parse /var/www/html/rupal-spikes/asset/parse.json resolve"
gzip -9 -n -c "$work/libraries.json" > "$here/libraries.json.gz"
gzip -9 -n -c "$work/parse.json" > "$here/parse.json.gz"
gzip -9 -n -c "$work/resolve.json" > "$here/resolve.json.gz"
# The source files of the enabled extensions, at their path below the web root.
rm -rf "$here/web"; mkdir -p "$here/web"
web=/home/dev/rupal-ref/web
python3 -I - "$here/libraries.json.gz" "$web" "$here/web" <<'EOF'
import gzip, json, os, shutil, sys
data = json.load(gzip.open(sys.argv[1]))
web, dst = sys.argv[2], sys.argv[3]
dirs = []
for ext in data["extensions"]:
    for d in (f"core/modules/{ext}", f"core/themes/{ext}", f"core/profiles/{ext}", f"modules/custom/{ext}"):
        if os.path.isdir(os.path.join(web, d)):
            dirs.append((ext, d))
            break
shutil.copy(os.path.join(web, "core/core.libraries.yml"), os.path.join(dst, "core.libraries.yml"))
os.makedirs(os.path.join(dst, "core"), exist_ok=True)
shutil.move(os.path.join(dst, "core.libraries.yml"), os.path.join(dst, "core/core.libraries.yml"))
for ext, d in dirs:
    os.makedirs(os.path.join(dst, d), exist_ok=True)
    for f in (f"{ext}.libraries.yml", f"{ext}.info.yml"):
        p = os.path.join(web, d, f)
        if os.path.isfile(p):
            shutil.copy(p, os.path.join(dst, d, f))
    comp = os.path.join(web, d, "components")
    if os.path.isdir(comp):
        for root, _, files in os.walk(comp):
            for f in files:
                if f.endswith((".component.yml", ".css", ".js")) and not f.endswith(".pcss.css"):
                    rel = os.path.relpath(os.path.join(root, f), web)
                    os.makedirs(os.path.dirname(os.path.join(dst, rel)), exist_ok=True)
                    # Only the names matter for the library; keep the YAML, empty the assets.
                    if f.endswith(".yml"):
                        shutil.copy(os.path.join(root, f), os.path.join(dst, rel))
                    else:
                        open(os.path.join(dst, rel), "w").close()
# Every *.libraries.yml of core (parse.json.gz).
for root, _, files in os.walk(os.path.join(web, "core")):
    for f in files:
        if f.endswith(".libraries.yml"):
            rel = os.path.relpath(os.path.join(root, f), web)
            os.makedirs(os.path.dirname(os.path.join(dst, rel)), exist_ok=True)
            shutil.copy(os.path.join(root, f), os.path.join(dst, rel))
print(len(dirs), "extension folders")
EOF
