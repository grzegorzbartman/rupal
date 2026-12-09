#!/usr/bin/env bash
# The /admin/modules forms on a scratch site: check a module and
# submit; the running server installs (or uninstalls) it, swaps its site, and
# the next request has (or no longer has) the module's routes and menu links.
#
#   pm_form.sh <base url> <module> [install|uninstall]
#
# Logs in through the real login form (admin/admin). Never run it against the
# reference site: it changes the module list.
set -euo pipefail
base="${1:?usage: pm_form.sh <base url> <module> [install|uninstall]}"
module="${2:?module}"
op="${3:-install}"
jar="$(mktemp)"
trap 'rm -f "$jar"' EXIT
c() { curl -s --noproxy '*' -c "$jar" -b "$jar" "$@"; }
field() { grep -o "name=\"$1\" value=\"[^\"]*\"" | head -1 | sed 's/.*value="//; s/"$//'; }
fb=$(c "$base/user/login" | field form_build_id)
c -o /dev/null -X POST "$base/user/login" --data-urlencode name=admin --data-urlencode pass=admin \
  --data-urlencode "form_build_id=$fb" --data-urlencode form_id=user_login_form --data-urlencode "op=Log in"
if [ "$op" = install ]; then
  path=/admin/modules; form_id=system_modules; box="modules[$module][enable]"; button=Install
else
  path=/admin/modules/uninstall; form_id=system_modules_uninstall; box="uninstall[$module]"; button=Uninstall
fi
page=$(c "$base$path")
fb=$(echo "$page" | field form_build_id)
tok=$(echo "$page" | field form_token)
code=$(c -o /dev/null -w '%{http_code} %{redirect_url}' -X POST "$base$path" \
  --data-urlencode "form_build_id=$fb" --data-urlencode "form_token=$tok" \
  --data-urlencode "form_id=$form_id" --data-urlencode "$box=1" --data-urlencode "op=$button")
echo "POST $path -> $code"
# The confirm step: dependencies or a non-stable module on
# install, always on uninstall.
confirm="${code#* }"
case "$confirm" in
  */admin/modules/list/confirm*|*/admin/modules/uninstall/confirm)
    cpage=$(c "$confirm")
    cfb=$(echo "$cpage" | field form_build_id)
    ctok=$(echo "$cpage" | field form_token)
    cid=$(echo "$cpage" | field form_id)
    if [ "$op" = install ]; then cbutton=Continue; else cbutton=Uninstall; fi
    ccode=$(c -o /dev/null -w '%{http_code} %{redirect_url}' -X POST "$confirm" \
      --data-urlencode "form_build_id=$cfb" --data-urlencode "form_token=$ctok" \
      --data-urlencode "form_id=$cid" --data-urlencode "op=$cbutton")
    echo "POST ${confirm#http://*/} -> $ccode"
    ;;
esac
c "$base$path" | grep -o 'Module <em[^.]*installed\.\|[0-9]* modules have been installed[^.]*\.\|The selected modules have been uninstalled\.\|The following reasons\? prevents\? [^<]*' \
  | sed 's/<[^>]*>//g' | head -2
echo "module listed as installed: $(c "$base/admin/modules" | grep -o "name=\"modules\[$module\]\[enable\]\"[^>]*" | grep -c checked || true)"
