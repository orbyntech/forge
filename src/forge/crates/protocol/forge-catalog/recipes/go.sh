# Go from go.dev, one folder per release line (`1.25`) or exact version.
go_builds() {
  curl -fsSL --retry 3 "https://go.dev/dl/?mode=json&include=all" 2>/dev/null \
    | sed -n 's/^ *"version": *"go\([0-9.]*\)".*/\1/p' | awk '!seen[$0]++' | grep -E "^$(echo "$VERSION" | sed 's/\./\\./g')(\\.|$)"
}
go_now() { [ ! -x "$PKG_HOME/bin/go" ] || "$PKG_HOME/bin/go" version | sed -n 's/^go version go\([0-9.]*\) .*/\1/p'; }
pkg_builds() { go_builds; }
pkg_versions() {
  _all="$(go_builds)"; _go="$(go_now)"
  printf '{"manager":"go.dev","package":"go","installed":%s,"candidate":%s,"running":%s,"available":%s}\n' \
    "$(json_str "$_go")" "$(json_str "$(echo "$_all" | head -1)")" "$(json_str "$_go")" "$(echo "$_all" | json_list)"
}
go_fetch() {
  command -v curl >/dev/null 2>&1 || os_install ca-certificates curl
  want_version="${BUILD:-$(go_builds | head -1)}"
  [ -n "$want_version" ] || die "go.dev lists no release of Go $VERSION"
  tarball="go$want_version.linux-$GOARCH.tar.gz"
  fetch "https://go.dev/dl/$tarball" "/tmp/$tarball"
  want=$(curl -fsSL "https://go.dev/dl/?mode=json&include=all" | tr '{' '\n' \
    | grep "\"filename\": *\"$tarball\"" | sed -n 's/.*"sha256": *"\([0-9a-f]*\)".*/\1/p' | head -1)
  [ -n "$want" ] || die "could not read the checksum of $tarball from go.dev"
  echo "$want  /tmp/$tarball" | sha256sum -c - >/dev/null || die "checksum mismatch for $tarball"
  rm -rf "$PKG_HOME"
  install -d -m 0755 "$PKG_HOME"
  tar -C "$PKG_HOME" --strip-components=1 -xzf "/tmp/$tarball"
  rm -f "/tmp/$tarball"
}
pkg_move() { go_fetch; }
pkg_install() {
  go_fetch
  ln -sf "$PKG_HOME/bin/go" /usr/local/bin/go
  pkg_env HOME "$PKG_HOME"
  pkg_env BIN "$PKG_HOME/bin/go"
}
pkg_uninstall() { rm -rf "$PKG_HOME"; rm -f /usr/local/bin/go; }
