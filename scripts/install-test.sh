#!/usr/bin/env bash
# Stages a release with a stand-in binary and runs install.sh into temporary directories:
# system and --user, then --uninstall. It never calls systemctl or touches the real system.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
root=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail() { echo "install-test: $*" >&2; exit 1; }

mkdir "$tmp/bin"
printf '#!/bin/sh\necho stand-in\n' > "$tmp/bin/easyshot"
chmod +x "$tmp/bin/easyshot"
packaging/stage.sh "$tmp/bin" "$root" "$tmp/stage"
[ -x "$tmp/stage/install.sh" ] || fail "stage.sh did not put an executable install.sh in the release"
[ "$(readlink "$tmp/stage/estudio")" = easyshot ] || fail "stage.sh did not put the link estudio in the release"

export EASYSHOT_NO_SYSTEMCTL=1
app_id=$(scripts/app-id.sh)

list() { (cd "$1" && find . -type f -o -type l | sort); }

check_exec() {
  local file=$1 want=$2
  grep -q "^Exec\(Start\)\?=$want " "$file" || fail "$file does not run $want"
  if grep -q '/usr/bin/easyshot' "$file"; then fail "$file still names /usr/bin/easyshot"; fi
}

sizes=$(for d in assets/icons/app/hicolor/*x*; do basename "$d"; done)
check_studio() {
  local bin=$1/bin share=$1/share exec=$2 size
  local entry=$share/applications/$app_id.studio.desktop icons=$share/icons/hicolor
  [ "$(readlink "$bin/estudio")" = easyshot ] || fail "$bin/estudio is not a link to easyshot"
  [ "$("$bin/estudio")" = stand-in ] || fail "$bin/estudio does not run easyshot"
  check_exec "$entry" "$exec"
  grep -qx "Icon=$app_id.studio" "$entry" || fail "$entry does not name its icon"
  grep -qx "StartupWMClass=$app_id.studio" "$entry" || fail "$entry does not name the Studio's window"
  for size in $sizes; do
    [ -f "$icons/$size/apps/$app_id.studio.png" ] || fail "no $size icon for Easy Studio in $icons"
  done
  [ -f "$icons/scalable/apps/$app_id.studio.svg" ] || fail "no scalable icon for Easy Studio in $icons"
  [ -f "$icons/symbolic/apps/$app_id.studio-symbolic.svg" ] || fail "no symbolic icon for Easy Studio in $icons"
}

grep -q '^pub const STUDIO_APP_ID: &str = app_id!("studio");' crates/es-protocol/src/lib.rs ||
  fail "the Studio's window id is no longer $app_id.studio, which its desktop entry names"
if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$tmp/stage/applications/$app_id.studio.desktop" || fail "the Easy Studio entry is not valid"
else
  echo "install-test: no desktop-file-validate, so the Easy Studio entry was not validated"
fi

sys=$tmp/sys
DESTDIR=$sys PREFIX=/opt/es "$tmp/stage/install.sh" >/dev/null
want="./opt/es/bin/easyshot
./opt/es/bin/estudio
./opt/es/lib/systemd/user/easyshot.service
./opt/es/share/applications/$app_id.desktop
./opt/es/share/applications/$app_id.open.desktop
./opt/es/share/applications/$app_id.studio.desktop
./opt/es/share/bash-completion/completions/easyshot
./opt/es/share/bash-completion/completions/estudio
./opt/es/share/dbus-1/services/$app_id.service
./opt/es/share/doc/easyshot/CHANGELOG.md
./opt/es/share/doc/easyshot/MANUAL.md
./opt/es/share/fish/vendor_completions.d/easyshot.fish
./opt/es/share/fish/vendor_completions.d/estudio.fish
./opt/es/share/licenses/easyshot/LICENSE
./opt/es/share/metainfo/$app_id.metainfo.xml
./opt/es/share/zsh/site-functions/_easyshot"
got=$(list "$sys" | grep -v '/share/icons/\|/share/licenses/easyshot/LICENSES/')
[ "$got" = "$want" ] || fail "system file list differs:
$got"
list "$sys" | grep -q "/share/icons/hicolor/scalable/apps/$app_id.svg" || fail "system install has no icon"
check_exec "$sys/opt/es/lib/systemd/user/easyshot.service" /opt/es/bin/easyshot
check_exec "$sys/opt/es/share/dbus-1/services/$app_id.service" /opt/es/bin/easyshot
check_exec "$sys/opt/es/share/applications/$app_id.open.desktop" /opt/es/bin/easyshot
check_studio "$sys/opt/es" /opt/es/bin/estudio
DESTDIR=$sys PREFIX=/opt/es "$tmp/stage/install.sh" >/dev/null || fail "a second install failed"
DESTDIR=$sys PREFIX=/opt/es "$tmp/stage/install.sh" --uninstall >/dev/null
[ -z "$(list "$sys")" ] || fail "system uninstall left files:
$(list "$sys")"

home=$tmp/home
mkdir "$home"
export HOME=$home XDG_CONFIG_HOME=$home/.config
"$tmp/stage/install.sh" --user >/dev/null
for f in .local/bin/easyshot .config/systemd/user/easyshot.service \
  ".local/share/dbus-1/services/$app_id.service" ".local/share/applications/$app_id.desktop" \
  ".local/share/icons/hicolor/scalable/apps/$app_id.svg" ".local/share/metainfo/$app_id.metainfo.xml" \
  .local/share/bash-completion/completions/easyshot .local/share/zsh/site-functions/_easyshot \
  .local/share/fish/vendor_completions.d/easyshot.fish .local/share/doc/easyshot/MANUAL.md; do
  [ -f "$home/$f" ] || fail "--user install has no $f"
done
check_exec "$home/.config/systemd/user/easyshot.service" "$home/.local/bin/easyshot"
check_exec "$home/.local/share/dbus-1/services/$app_id.service" "$home/.local/bin/easyshot"
check_exec "$home/.local/share/applications/$app_id.open.desktop" "$home/.local/bin/easyshot"
check_studio "$home/.local" "$home/.local/bin/estudio"
"$tmp/stage/install.sh" --user --uninstall >/dev/null
[ -z "$(list "$home")" ] || fail "--user uninstall left files:
$(list "$home")"

echo "install-test: ok"
