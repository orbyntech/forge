#!/bin/sh
# Orbyn Forge recipe prelude. Runs as root via the node helper with a clean
# environment; see forge-catalog for the contract.
set -eu
umask 022
export DEBIAN_FRONTEND=noninteractive
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

ID="$FORGE_PKG_ID"
VERSION="$FORGE_PKG_VERSION"
PKG_HOME="/opt/forge/pkgs/$ID/$VERSION"
PKG_DATA="/var/lib/forge/pkgs/$ID"
PKG_ENV="/etc/forge/pkgs/$ID.env"
SERVICE=""        # recipes set the service unit name
PROC=""           # process pattern for status without systemd (default: SERVICE)
CONTAINER=""      # or the container name, for container packages
OS_PKG=""         # the OS package whose version is the installed build (apt/dnf)
UPGRADE_WITH=""   # sibling packages released with OS_PKG (same build), upgraded together
BUILD="${FORGE_PKG_BUILD:-}"  # exact build to install or upgrade to (validated)
IMAGE=""          # container packages: the image repository, without a tag
NO_HOLD=""        # set for packages the OS itself needs: never held back
PROBE=""          # a scratch folder while versions are listed; the node is not changed

log() { printf 'forge: %s\n' "$*"; }
# step <command…>: shows the command about to run, shell style (`$ …`), in
# the console. Never pass secrets to it: they would be shown.
step() { printf '$ %s\n' "$*"; }
die() { printf 'forge: error: %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------- platform
if [ -r /etc/os-release ]; then . /etc/os-release; fi
OS_ID="${ID_LIKE:-} ${ID:-}"
ID="$FORGE_PKG_ID"   # os-release also defines ID
CODENAME="${VERSION_CODENAME:-}"
VERSION="$FORGE_PKG_VERSION"
case "$(uname -m)" in
  x86_64|amd64) ARCH=amd64; GOARCH=amd64 ;;
  aarch64|arm64) ARCH=arm64; GOARCH=arm64 ;;
  *) die "unsupported architecture $(uname -m)" ;;
esac

is_debian_like() { case "$OS_ID" in *debian*|*ubuntu*) return 0 ;; esac; return 1; }
is_rhel_like() { case "$OS_ID" in *rhel*|*fedora*|*centos*|*rocky*|*almalinux*|*" ol") return 0 ;; esac; return 1; }
need_debian() { is_debian_like || die "this package supports Debian and Ubuntu only (found: ${PRETTY_NAME:-unknown})"; }
# deb (Debian, Ubuntu) or rpm (RHEL, Rocky, Alma, Fedora); empty otherwise.
os_family() { if is_debian_like; then echo deb; elif is_rhel_like; then echo rpm; fi; }
need_supported() { [ -n "$(os_family)" ] || die "unsupported distribution: ${PRETTY_NAME:-unknown} (Debian, Ubuntu, RHEL, Rocky and Alma are supported)"; }
# Major release on RHEL-likes (9 for 9.4); repositories are per major.
EL_MAJOR="${VERSION_ID%%.*}"
RPM_ARCH="$(uname -m)"
has_systemd() { [ -d /run/systemd/system ]; }

# ---------------------------------------------------------------- packages
# Wait up to five minutes for another apt or dpkg run (unattended-upgrades,
# another install) instead of failing on the dpkg lock. dnf waits by itself.
APT_LOCK="-o DPkg::Lock::Timeout=300"
APT_UPDATED=""
apt_update() { [ -n "$APT_UPDATED" ] || { step apt-get update; apt-get $APT_LOCK update -q; APT_UPDATED=1; }; }
# With an exact build the package may be held at another one (os_hold).
# The packages built from the same source then follow the exact build too:
# they often need each other at the same version.
apt_install() { need_debian; apt_update; apt_follow; step apt-get install -y "$@"; apt-get $APT_LOCK $APT_PIN install -y -q --no-install-recommends ${BUILD:+--allow-change-held-packages} "$@"; }
APT_PIN=""
apt_follow() {
  [ -n "$BUILD" ] && [ -n "$OS_PKG" ] && [ -z "$APT_PIN" ] || return 0
  _src="$(apt-cache show "$OS_PKG=$BUILD" 2>/dev/null | awk '/^Source:/ {print $2; exit}')"
  _prefs="$(mktemp)"; chmod 0644 "$_prefs"
  [ ! -f /etc/apt/preferences ] || cat /etc/apt/preferences > "$_prefs"
  printf '\nPackage: src:%s\nPin: version %s\nPin-Priority: 1001\n' "${_src:-$OS_PKG}" "$BUILD" >> "$_prefs"
  APT_PIN="-o Dir::Etc::Preferences=$_prefs"
}
apt_remove() { apt-mark unhold "$@" >/dev/null 2>&1 || true; apt-get $APT_LOCK purge -y -qq "$@" >/dev/null 2>&1 || true; apt-get $APT_LOCK autoremove -y -qq >/dev/null 2>&1 || true; }
installed_deb() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q "install ok installed"; }

# apt_repo <name> <key-url> <deb-line-without-signed-by>
# The repository is checked at once (only its own index is fetched); one
# that fails (bad key, wrong suite, unreachable) is removed again, so it can
# never block later apt runs on the node.
apt_repo() {
  need_debian
  if [ -n "$PROBE" ]; then
    grep -qsF " $3" "/etc/apt/sources.list.d/forge-$1.list" && return 0  # already on the node
    # Only read for version numbers: an install checks the signing key.
    echo "deb [trusted=yes] $3" > "$PROBE/sources/forge-$1.list"
    return 0
  fi
  apt_install ca-certificates curl gnupg
  install -d -m 0755 /etc/apt/keyrings
  _key="/etc/apt/keyrings/forge-$1.gpg"
  _list="/etc/apt/sources.list.d/forge-$1.list"
  step curl -fsSL "$2" "| gpg --dearmor  # $1 repository key"
  curl -fsSL --retry 3 "$2" | gpg --dearmor --yes -o "$_key.new" \
    || { rm -f "$_key.new"; die "cannot download the signing key for the $1 repository ($2)"; }
  mv -f "$_key.new" "$_key"
  chmod 0644 "$_key"
  echo "deb [signed-by=$_key] $3" > "$_list"
  if ! _err="$(apt-get $APT_LOCK update -qq -o Dir::Etc::sourcelist="$_list" -o Dir::Etc::sourceparts=- \
        -o APT::Get::List-Cleanup=0 2>&1 >/dev/null)" || printf '%s' "$_err" | grep -qE '^(E|W):.*(not signed|NO_PUBKEY|EXPKEYSIG|404|Release file)'; then
    rm -f "$_list" "$_key"
    die "the $1 repository could not be used and was removed: $(printf '%s' "$_err" | grep -E '^(E|W):' | head -2 | tr '\n' ' ')"
  fi
  APT_UPDATED=""
}

# ---------------------------------------------------------------- versions
# The node's package manager: apt, dnf or yum (empty if none).
pkg_mgr() {
  if is_debian_like && command -v apt-get >/dev/null 2>&1; then echo apt
  elif command -v dnf >/dev/null 2>&1; then echo dnf
  elif command -v yum >/dev/null 2>&1; then echo yum
  fi
}
# pinned <pkg>: the package spec for the requested build (or the package).
pinned() {
  if [ -z "$BUILD" ]; then echo "$1"; return; fi
  case "$(pkg_mgr)" in apt) echo "$1=$BUILD" ;; *) echo "$1-$BUILD" ;; esac
}
# A build without its epoch: RPM packages of one release may differ in it.
no_epoch() { echo "${1#*:}"; }
# pinned_if <pkg>: at the requested build when the repositories offer the
# package at it, else the bare package.
pinned_if() {
  if [ -n "$BUILD" ]; then
    _b="$(os_installed "$1")"
    if [ -n "$_b" ] && [ "$(no_epoch "$_b")" = "$(no_epoch "$BUILD")" ]; then ( BUILD="$_b"; pinned "$1" ); return; fi
    _b="$(os_builds "$1" | while read -r _o; do [ "$(no_epoch "$_o")" = "$(no_epoch "$BUILD")" ] || continue; echo "$_o"; break; done)"
    if [ -n "$_b" ]; then ( BUILD="$_b"; pinned "$1" ); return; fi
  fi
  echo "$1"
}
# The packages released with OS_PKG, at the requested build. An older build
# needs them named, or the package manager picks their newest one.
siblings() {
  [ -n "$BUILD" ] || return 0
  for _s in $UPGRADE_WITH; do _p="$(pinned_if "$_s")"; [ "$_p" = "$_s" ] || echo "$_p"; done
}
# os_builds <pkg>: every build the node's repositories offer, newest first.
os_builds() {
  case "$(pkg_mgr)" in
    apt) apt-cache $APT_PROBE madison "$1" 2>/dev/null | awk -F'|' '{gsub(/ /, "", $2); if (!seen[$2]++) print $2}' ;;
    dnf|yum) "$(pkg_mgr)" -q $DNF_PROBE repoquery --showduplicates --arch "$RPM_ARCH,noarch" --qf '%{evr}\n' "$1" 2>/dev/null \
      | grep . | sort -Vru ;;
  esac
}
APT_PROBE=""
DNF_PROBE=""
os_offers() { os_builds "$1" | grep -qxF "$2"; }
# Keeps the installed build in place when the node's packages are upgraded
# outside Forge. Forge's own updates move it.
hold_list() {
  _cur="$(no_epoch "$(os_installed "$OS_PKG")")"
  echo "$OS_PKG"
  for _s in $UPGRADE_WITH; do [ "$(no_epoch "$(os_installed "$_s")")" != "$_cur" ] || echo "$_s"; done
}
os_hold() {
  [ -z "$NO_HOLD" ] && [ -n "$OS_PKG" ] && [ -n "$(os_installed "$OS_PKG")" ] || return 0
  case "$(pkg_mgr)" in
    # shellcheck disable=SC2046
    apt) apt-mark hold $(hold_list) >/dev/null ;;
    dnf|yum)
      "$DNF_BIN" -q versionlock list >/dev/null 2>&1 || "$DNF_BIN" install -y -q 'dnf-command(versionlock)' >/dev/null 2>&1 || true
      # shellcheck disable=SC2046
      "$DNF_BIN" -q versionlock add $(hold_list) >/dev/null 2>&1 \
        || log "warning: could not lock $OS_PKG; a dnf upgrade on this node can move it" ;;
  esac
}
os_unhold() {
  case "$(pkg_mgr)" in
    # shellcheck disable=SC2046
    apt) apt-mark unhold $(hold_list) >/dev/null 2>&1 || true ;;
    # shellcheck disable=SC2046
    dnf|yum) "$DNF_BIN" -q versionlock delete $(hold_list) >/dev/null 2>&1 || true ;;
  esac
}
os_held() {
  case "$(pkg_mgr)" in
    apt) apt-mark showhold "$1" 2>/dev/null | grep -q . ;;
    dnf|yum) "$DNF_BIN" -q versionlock list 2>/dev/null | grep -qF "$1" ;;
    *) return 1 ;;
  esac
}
# Refreshes package indexes at most once an hour (read-only otherwise).
os_refresh() {
  case "$(pkg_mgr)" in
    apt) [ -n "$(find /var/lib/apt/lists -maxdepth 0 -mmin -60 2>/dev/null)" ] || apt-get $APT_LOCK update -qq >/dev/null 2>&1 || true ;;
    dnf|yum) "$(pkg_mgr)" -q makecache >/dev/null 2>&1 || true ;;
  esac
}
os_installed() {
  case "$(pkg_mgr)" in
    apt) dpkg-query -W -f='${Status} ${Version}' "$1" 2>/dev/null | sed -n 's/^\(install\|hold\) ok installed //p' ;;
    dnf|yum) rpm -q --qf '%|EPOCH?{%{EPOCH}:}:{}|%{VERSION}-%{RELEASE}\n' "$1" 2>/dev/null | grep -v 'not installed' | tail -1 || true ;;
  esac
}
os_candidate() {
  case "$(pkg_mgr)" in
    apt) apt-cache policy "$1" 2>/dev/null | awk '/Candidate:/ {print $2}' | grep -v '(none)' || true ;;
    dnf|yum) "$(pkg_mgr)" -q repoquery --latest-limit 1 --arch "$RPM_ARCH,noarch" --qf '%{evr}' "$1" 2>/dev/null | tail -1 || true ;;
  esac
}
# Moves OS_PKG (and installed UPGRADE_WITH siblings) to BUILD, or to the
# newest candidate, without touching other packages. With GO_BACK set, BUILD
# may be older than what is installed.
GO_BACK=""
os_upgrade() {
  _pkgs="$(pinned "$1")"
  _cur="$(no_epoch "$(os_installed "$1")")"
  _held=""; if os_held "$1"; then _held=1; os_unhold; fi
  for _p in $UPGRADE_WITH; do
    # Only siblings on the same build as the main package move with it.
    if [ -n "$_cur" ] && [ "$(no_epoch "$(os_installed "$_p")")" = "$_cur" ]; then _pkgs="$_pkgs $(pinned_if "$_p")"; fi
  done
  case "$(pkg_mgr)" in
    # shellcheck disable=SC2086
    apt) apt_update; apt_follow; apt-get $APT_LOCK $APT_PIN install -y -qq --only-upgrade --no-install-recommends ${GO_BACK:+--allow-downgrades} \
           -o Dpkg::Options::=--force-confold $_pkgs >/dev/null || { [ -z "$_held" ] || os_hold; die "apt could not install $_pkgs"; } ;;
    # shellcheck disable=SC2086
    dnf|yum) _verb=upgrade; [ -z "$GO_BACK" ] || _verb=downgrade
      "$(pkg_mgr)" -y -q $_verb $_pkgs >/dev/null || { [ -z "$_held" ] || os_hold; die "dnf could not install $_pkgs"; } ;;  # changed configs are kept (.rpmnew)
    *) die "no supported package manager on this node" ;;
  esac
  [ -z "$_held" ] || os_hold
}
json_str() { printf '"%s"' "$(printf '%s' "$1" | tr -cd 'A-Za-z0-9.+~:_ ()/-' | cut -c1-120)"; }
# Recipes may override: prints the version the running service reports.
pkg_running() { :; }
# Recipes may override: what to do after the OS package was upgraded.
pkg_after_upgrade() { if [ -n "$CONTAINER$SERVICE" ]; then pkg_restart; fi; }
# Newest first by version, so the cut in json_list drops the oldest.
sort_builds() { awk '{v = $0; sub(/^[0-9]+:/, "", v); print v "\t" $0}' | sort -t "$(printf '\t')" -k1,1Vr | cut -f2-; }
json_list() { # one string per line on stdin
  _n=0; printf '['
  while read -r _l; do
    [ -n "$_l" ] || continue
    [ "$_n" = 0 ] || printf ','
    json_str "$_l"; _n=$((_n + 1)); [ "$_n" -lt 40 ] || break
  done
  printf ']'
}
pkg_versions() {
  if [ -n "$CONTAINER" ]; then ctr_versions; return; fi
  if [ -z "$OS_PKG" ]; then echo '{"manager":"manual"}'; return; fi
  os_refresh
  _run="$(pkg_running 2>/dev/null | head -1 || true)"
  _hold=false; if os_held "$OS_PKG"; then _hold=true; fi
  printf '{"manager":%s,"package":%s,"installed":%s,"candidate":%s,"running":%s,"held":%s,"available":%s}\n' \
    "$(json_str "$(pkg_mgr)")" "$(json_str "$OS_PKG")" "$(json_str "$(os_installed "$OS_PKG")")" \
    "$(json_str "$(os_candidate "$OS_PKG")")" "$(json_str "$_run")" "$_hold" "$(os_builds "$OS_PKG" | json_list)"
}
# Recipes override pkg_repo to add the vendor's repository, and pkg_builds
# when the versions do not come from OS_PKG in a package repository.
pkg_repo() { :; }
pkg_builds() { os_builds "$OS_PKG"; }
# pkg_available: the builds an install could use, newest first. The vendor
# repository is read from a scratch folder; nothing on the node changes.
pkg_available() {
  _dir="$PROBE/$VERSION"; rm -rf "$_dir"
  mkdir -p "$_dir/sources" "$_dir/lists/partial" "$_dir/cache/archives/partial"
  chmod -R 0755 "$PROBE"  # apt fetches as its own user
  ( PROBE="$_dir"; pkg_repo ) >/dev/null
  pkg_builds
  [ -n "$(ls "$_dir/sources")" ] || return 0
  case "$(pkg_mgr)" in
    apt)
      APT_PROBE="-o Dir::Etc::sourcelist=/dev/null -o Dir::Etc::sourceparts=$_dir/sources -o Dir::State::lists=$_dir/lists -o Dir::Cache=$_dir/cache"
      # shellcheck disable=SC2086
      apt-get $APT_LOCK $APT_PROBE update -qq >&2 || log "warning: the vendor repository of $ID $VERSION could not be read" >&2 ;;
    dnf|yum) DNF_PROBE="--setopt=reposdir=$_dir/sources --setopt=cachedir=$_dir/cache" ;;
  esac
  pkg_builds
}

# ---------------------------------------------------------------- deb + rpm
DNF_BIN="$(command -v dnf || command -v yum || true)"
# os_install <packages…>: apt or dnf, whichever the node has.
os_install() {
  case "$(os_family)" in
    deb) apt_install "$@" ;;
    rpm) step "$(basename "$DNF_BIN")" install -y "$@"; "$DNF_BIN" install -y "$@" ;;
    *) need_supported ;;
  esac
}
os_remove() {
  case "$(os_family)" in
    deb) apt_remove "$@" ;;
    rpm) "$DNF_BIN" -q versionlock delete "$@" >/dev/null 2>&1 || true; "$DNF_BIN" remove -y -q "$@" >/dev/null 2>&1 || true ;;
  esac
}
# rpm_repo <name> <baseurl> <gpg-key-url>
rpm_repo() {
  _repos="${PROBE:+$PROBE/sources}"
  cat > "${_repos:-/etc/yum.repos.d}/forge-$1.repo" <<REPO
[forge-$1]
name=forge-$1
baseurl=$2
enabled=1
gpgcheck=1
gpgkey=$3
REPO
  [ -z "$PROBE" ] || return 0
  # Checked at once; a repository dnf cannot use is removed again.
  if ! "$DNF_BIN" -q makecache --disablerepo='*' --enablerepo="forge-$1" >/dev/null 2>&1; then
    rm -f "/etc/yum.repos.d/forge-$1.repo"
    die "the $1 repository ($2) could not be used and was removed"
  fi
}
# rpm_repo_file <name> <url of a .repo file>
rpm_repo_file() { _repos="${PROBE:+$PROBE/sources}"; curl -fsSL --retry 3 "$2" -o "${_repos:-/etc/yum.repos.d}/forge-$1.repo"; }
# The distribution's own module of this name would shadow the vendor's.
module_off() { [ -n "$PROBE" ] || "$DNF_BIN" -qy module disable "$1" >/dev/null 2>&1 || true; }
# EPEL (and CRB, which EPEL packages often need) on RHEL-likes.
epel_enable() {
  rpm -q epel-release >/dev/null 2>&1 && return 0
  if [ -n "$PROBE" ]; then
    rpm_repo epel "https://dl.fedoraproject.org/pub/epel/$EL_MAJOR/Everything/$RPM_ARCH/" \
      "https://dl.fedoraproject.org/pub/epel/RPM-GPG-KEY-EPEL-$EL_MAJOR"
    return 0
  fi
  "$DNF_BIN" install -y -q epel-release >/dev/null 2>&1 \
    || "$DNF_BIN" install -y -q "https://dl.fedoraproject.org/pub/epel/epel-release-latest-$EL_MAJOR.noarch.rpm" >/dev/null
  "$DNF_BIN" config-manager --set-enabled crb >/dev/null 2>&1 \
    || { "$DNF_BIN" install -y -q dnf-plugins-core >/dev/null 2>&1 && "$DNF_BIN" config-manager --set-enabled crb >/dev/null 2>&1; } || true
}
# Whether a raw iptables INPUT chain drops what no rule accepts (a DROP
# policy or a final REJECT/DROP, as on Oracle's Ubuntu images).
fw_iptables_blocks() {
  command -v iptables >/dev/null 2>&1 || return 1
  iptables -S INPUT 2>/dev/null | grep -qE '^-P INPUT DROP$|^-A INPUT -j (REJECT|DROP)( |$)'
}
# Saves the iptables rules so they survive a reboot, where a saver exists.
fw_iptables_save() {
  if command -v netfilter-persistent >/dev/null 2>&1; then
    netfilter-persistent save >/dev/null 2>&1
  elif [ -d /etc/iptables ]; then
    iptables-save > /etc/iptables/rules.v4
  elif [ -f /etc/sysconfig/iptables ]; then
    iptables-save > /etc/sysconfig/iptables
  else
    echo "warning: opened TCP $1 in iptables, but found no way to save it; it is lost on reboot" >&2
  fi
}
# Opens a TCP port in an active host firewall (firewalld, ufw or a raw
# iptables INPUT chain that rejects by default); no-op when nothing blocks.
fw_open() {
  if command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
    firewall-cmd -q --permanent --add-port="$1/tcp" && firewall-cmd -q --reload
  elif command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q '^Status: active'; then
    ufw allow "$1/tcp" >/dev/null
  elif fw_iptables_blocks; then
    if ! iptables -C INPUT -p tcp --dport "$1" -m comment --comment forge-package -j ACCEPT 2>/dev/null; then
      iptables -I INPUT 1 -p tcp --dport "$1" -m comment --comment forge-package -j ACCEPT
      fw_iptables_save "$1"
    fi
  elif command -v nft >/dev/null 2>&1 && nft list chain inet filter input 2>/dev/null | grep -qE 'policy drop|reject|drop'; then
    echo "warning: an nftables input chain may block TCP $1; Forge does not edit nftables rules, open the port yourself" >&2
  fi
}
fw_close() {
  if command -v firewall-cmd >/dev/null 2>&1 && firewall-cmd --state >/dev/null 2>&1; then
    firewall-cmd -q --permanent --remove-port="$1/tcp" 2>/dev/null && firewall-cmd -q --reload
  elif command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -q '^Status: active'; then
    ufw delete allow "$1/tcp" >/dev/null 2>&1 || true
  elif command -v iptables >/dev/null 2>&1 && iptables -C INPUT -p tcp --dport "$1" -m comment --comment forge-package -j ACCEPT 2>/dev/null; then
    iptables -D INPUT -p tcp --dport "$1" -m comment --comment forge-package -j ACCEPT
    fw_iptables_save "$1"
  fi
}
# Exposed services: open the port only when bound to all interfaces.
fw_for_bind() { if [ "${FORGE_P_BIND:-localhost}" = all ]; then fw_open "$1"; else fw_close "$1"; fi; }
selinux_on() { command -v getenforce >/dev/null 2>&1 && [ "$(getenforce)" != Disabled ]; }
# Lets a service listen on a non-default port under SELinux (type e.g. postgresql_port_t).
selinux_port() {
  selinux_on || return 0
  command -v semanage >/dev/null 2>&1 || os_install policycoreutils-python-utils
  semanage port -a -t "$1" -p tcp "$2" 2>/dev/null || semanage port -m -t "$1" -p tcp "$2" 2>/dev/null || true
}

# port_free <port>: on first install, refuse a port another program listens on.
port_free() {
  [ -n "$OS_PKG" ] && [ -n "$(os_installed "$OS_PKG")" ] && return 0  # reinstall/repair
  if command -v ss >/dev/null 2>&1; then
    _who="$(ss -ltnpH "sport = :$1" 2>/dev/null | sed -n 's/.*users:(("\([^"]*\)".*/\1/p' | head -1)"
    [ -z "$(ss -ltnH "sport = :$1" 2>/dev/null)" ] || die "port $1 is already in use${_who:+ by $_who}; choose another port"
  fi
}
need_systemd() { has_systemd || die "$ID needs systemd on the node"; }
# wait_http <url> [seconds]: until the URL answers (any HTTP status).
wait_http() {
  _i=0
  until curl -sk -o /dev/null -m 3 "$1"; do
    _i=$((_i + 1)); [ "$_i" -lt "${2:-60}" ] || die "$ID did not answer on $1"; sleep 1
  done
}
# Grafana Labs repository (Grafana, Loki).
repo_grafana() {
  case "$(os_family)" in
    deb) apt_repo grafana https://apt.grafana.com/gpg.key "https://apt.grafana.com stable main" ;;
    rpm) rpm_repo grafana https://rpm.grafana.com https://rpm.grafana.com/gpg.key ;;
  esac
}

# fetch <url> <dest>
fetch() { command -v curl >/dev/null 2>&1 || os_install ca-certificates curl; curl -fsSL --retry 3 "$1" -o "$2"; }

# ---------------------------------------------------------------- services
svc() { # svc start|stop|restart|enable|disable|status <name>
  _a="$1"; _n="$2"
  if has_systemd; then
    case "$_a" in
      status) systemctl is-active --quiet "$_n" && echo running || echo stopped ;;
      enable) step systemctl enable --now "$_n"; systemctl enable --now "$_n" >/dev/null 2>&1 ;;
      disable) step systemctl disable --now "$_n"; systemctl disable --now "$_n" >/dev/null 2>&1 || true ;;
      *) step systemctl "$_a" "$_n"; systemctl "$_a" "$_n" ;;
    esac
  else
    # No systemd (containers): SysV scripts shipped by the packages.
    case "$_a" in
      status)
        if service "$_n" status >/dev/null 2>&1 || pgrep -f "${PROC:-$_n}" >/dev/null 2>&1; then echo running; else echo stopped; fi ;;
      enable) service "$_n" start >/dev/null 2>&1 || service "$_n" restart ;;
      disable) service "$_n" stop >/dev/null 2>&1 || true ;;
      *) service "$_n" "$_a" ;;
    esac
  fi
}

# ---------------------------------------------------------------- containers
need_docker() { command -v docker >/dev/null 2>&1 || die "Docker is not installed on this node; install the Docker Engine package first"; }
ctr_status() { docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null | grep -q true && echo running || echo stopped; }

# The tag to run: the exact version, else the one the recipe gives its channel.
ctr_tag() { echo "${BUILD:-$1}"; }
# The tag of the installed container, or nothing.
ctr_now() { docker inspect -f '{{.Config.Image}}' "$CONTAINER" 2>/dev/null | sed -n "s|^$IMAGE:\([^@]*\).*|\1|p"; }
ctr_label() { docker inspect -f "{{index .Config.Labels \"$1\"}}" "$CONTAINER" 2>/dev/null | grep -v '^<no value>$' | grep . || true; }
# What the container runs: its tag, the image's digest and the version the
# image names in its labels.
ctr_versions() {
  if ! command -v docker >/dev/null 2>&1 || ! docker inspect "$CONTAINER" >/dev/null 2>&1; then
    echo '{"manager":"docker"}'; return
  fi
  _ref="$(docker inspect -f '{{.Config.Image}}' "$CONTAINER")"; _ref="${_ref%%@*}"
  _digest="$(docker image inspect -f '{{range .RepoDigests}}{{println .}}{{end}}' "$(docker inspect -f '{{.Image}}' "$CONTAINER")" 2>/dev/null \
    | sed -n "s|^$IMAGE@||p" | head -1)"
  # Not the OCI version label: many images inherit the one of their base image.
  _run="$(ctr_label com.microsoft.version)"
  printf '{"manager":"docker","package":%s,"installed":%s,"candidate":"","running":%s,"digest":%s}\n' \
    "$(json_str "$IMAGE")" "$(json_str "${_ref##*:}")" "$(json_str "$_run")" "$(json_str "$_digest")"
}
# Waits until the container is up and stays up (its health check, if any).
ctr_settled() {
  _i=0; _up=0
  while [ "$_i" -lt "${1:-90}" ]; do
    _st="$(docker inspect -f '{{.State.Running}} {{.RestartCount}} {{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}' "$CONTAINER" 2>/dev/null)"
    case "$_st" in
      "true 0 healthy") return 0 ;;
      "true 0 none") _up=$((_up + 1)); [ "$_up" -lt 10 ] || return 0 ;;
      "true 0 starting") ;;
      *) return 1 ;;
    esac
    _i=$((_i + 1)); sleep 1
  done
  return 1
}
# Replaces the container by one of BUILD. The old one is kept, stopped,
# until the new one stays up; otherwise it comes back. Data is a host
# folder, so neither step touches it.
ctr_upgrade() {
  [ -n "$BUILD" ] || die "no version was named"
  need_docker
  _old="$CONTAINER-forge-previous"
  step docker pull "$IMAGE:$BUILD"
  docker pull -q "$IMAGE:$BUILD" >/dev/null || die "cannot pull $IMAGE:$BUILD; nothing was changed"
  # After a crash between the two steps the old container has this name.
  if docker inspect "$CONTAINER" >/dev/null 2>&1; then
    if docker inspect "$_old" >/dev/null 2>&1; then docker rm -f "$CONTAINER" >/dev/null; else docker rename "$CONTAINER" "$_old"; fi
  fi
  docker inspect "$_old" >/dev/null 2>&1 || die "$CONTAINER is not installed"
  step docker stop "$CONTAINER"
  docker stop -t 60 "$_old" >/dev/null
  if ( pkg_install ) && ctr_settled 90; then docker rm -f "$_old" >/dev/null; return 0; fi
  docker logs --tail 20 "$CONTAINER" 2>&1 || true
  docker rm -f "$CONTAINER" >/dev/null 2>&1 || true
  docker rename "$_old" "$CONTAINER" && docker start "$CONTAINER" >/dev/null
  if ctr_settled 60; then die "$IMAGE:$BUILD did not stay up; the version before it runs again"; fi
  die "$IMAGE:$BUILD did not stay up, and the version before it does not start either; see docker logs $CONTAINER"
}

# ---------------------------------------------------------------- env file
gen_secret() { head -c 24 /dev/urandom | base64 | tr -d '/+=\n' | cut -c1-28; }
pkg_env_get() { if [ -f "$PKG_ENV" ]; then sed -n "s/^$1=//p" "$PKG_ENV" | tail -1; fi; }
# pkg_env KEY VALUE — sets FORGE_PKG_<ID>_<KEY> in the package env file.
pkg_env() {
  install -d -m 0755 /etc/forge/pkgs
  _k="FORGE_PKG_$(echo "$ID" | tr 'a-z-' 'A-Z_')_$1"
  touch "$PKG_ENV"; chmod 0600 "$PKG_ENV"
  grep -v "^$_k=" "$PKG_ENV" > "$PKG_ENV.tmp" || true
  printf '%s=%s\n' "$_k" "$2" >> "$PKG_ENV.tmp"
  mv -f "$PKG_ENV.tmp" "$PKG_ENV"; chmod 0600 "$PKG_ENV"
}
# Reuses a generated secret across re-installs.
pkg_secret() {
  _k="FORGE_PKG_$(echo "$ID" | tr 'a-z-' 'A-Z_')_$1"
  _v="$(pkg_env_get "$_k")"
  [ -n "$_v" ] || _v="$(gen_secret)"
  pkg_env "$1" "$_v"
  printf '%s' "$_v"
}
bind_addr() { [ "${FORGE_P_BIND:-localhost}" = all ] && echo 0.0.0.0 || echo 127.0.0.1; }

# ---------------------------------------------------------------- defaults
# Runtimes (no service, no container) have nothing to start or stop.
pkg_start() { if [ -n "$CONTAINER" ]; then step docker start "$CONTAINER"; docker start "$CONTAINER" >/dev/null; elif [ -n "$SERVICE" ]; then svc start "$SERVICE"; fi; }
pkg_stop() { if [ -n "$CONTAINER" ]; then step docker stop "$CONTAINER"; docker stop "$CONTAINER" >/dev/null; elif [ -n "$SERVICE" ]; then svc stop "$SERVICE"; fi; }
pkg_restart() { if [ -n "$CONTAINER" ]; then step docker restart "$CONTAINER"; docker restart "$CONTAINER" >/dev/null; elif [ -n "$SERVICE" ]; then svc restart "$SERVICE"; fi; }
pkg_status() {
  if [ -n "$CONTAINER" ]; then
    command -v docker >/dev/null 2>&1 && docker inspect "$CONTAINER" >/dev/null 2>&1 || { echo not-installed; return; }
    ctr_status "$CONTAINER"
  elif [ -n "$SERVICE" ]; then
    svc status "$SERVICE"
  else
    [ -d "$PKG_HOME" ] || [ -f "$PKG_ENV" ] && echo running || echo not-installed
  fi
}

# Gives the service up to a minute to run, and checks that it stays up.
svc_settled() {
  [ -n "$SERVICE" ] || return 0
  _i=0
  until [ "$(pkg_status)" = running ]; do _i=$((_i + 1)); [ "$_i" -lt 60 ] || return 1; sleep 1; done
  sleep 3
  [ "$(pkg_status)" = running ]
}

forge_dispatch() {
  case "${1:-}" in
    install)
      install -d -m 0755 "$PKG_DATA" /etc/forge/pkgs
      # Installing again repairs: it keeps the version that is there.
      if [ -z "$BUILD" ] && [ -n "$OS_PKG" ] && os_held "$OS_PKG"; then BUILD="$(os_installed "$OS_PKG")"; fi
      if [ -z "$BUILD" ] && [ -n "$CONTAINER" ] && command -v docker >/dev/null 2>&1; then
        BUILD="$(ctr_now)"
      elif [ -n "$CONTAINER" ] && command -v docker >/dev/null 2>&1; then
        _now="$(ctr_now)"
        [ -z "$_now" ] || [ "$_now" = "$BUILD" ] || die "$IMAGE:$_now is installed; use Update to move it to $BUILD"
      fi
      # An exact build is looked up in fresh indexes.
      if [ -n "$BUILD" ] && [ -n "$OS_PKG" ] && is_debian_like; then apt_update; fi
      if [ -n "$OS_PKG" ] && [ -n "$BUILD" ] && [ -n "$(os_installed "$OS_PKG")" ] && [ "$(os_installed "$OS_PKG")" != "$BUILD" ]; then
        die "$OS_PKG $(os_installed "$OS_PKG") is installed; use Update to move it to $BUILD"
      fi
      pkg_install
      if [ -n "$OS_PKG" ] && [ -n "$BUILD" ] && [ -z "$NO_HOLD" ]; then
        _now="$(os_installed "$OS_PKG")"
        [ "$_now" = "$BUILD" ] || die "$OS_PKG is at $_now after the install, not $BUILD"
        os_hold
      fi
      pkg_env VERSION "$VERSION"
      log "installed $ID $VERSION${BUILD:+ ($BUILD)}"
      log "versions: $(pkg_versions)"
      pkg_status ;;
    uninstall) pkg_uninstall; rm -f "$PKG_ENV"; log "uninstalled $ID"; echo not-installed ;;
    start) pkg_start; pkg_status ;;
    stop) pkg_stop; pkg_status ;;
    restart) pkg_restart; pkg_status ;;
    status) pkg_status ;;
    versions) pkg_versions ;;
    upgrade|rollback)
      if [ -n "$CONTAINER" ]; then
        ctr_upgrade
        log "updated $CONTAINER to $BUILD"
      elif command -v pkg_move >/dev/null 2>&1; then
        # Neither a container nor an OS package: the recipe replaces it.
        pkg_move
        log "updated $ID to $BUILD"
      else
        [ -n "$OS_PKG" ] || die "$ID is not installed from a package repository; update it manually"
        [ -n "$(os_installed "$OS_PKG")" ] || die "$OS_PKG is not installed"
        [ "$1" = upgrade ] || GO_BACK=1
        os_upgrade "$OS_PKG"
        pkg_after_upgrade
        _now="$(os_installed "$OS_PKG")"
        [ -z "$BUILD" ] || [ "$_now" = "$BUILD" ] || die "$OS_PKG is at $_now after the update, not $BUILD"
        log "updated $OS_PKG to $_now"
        log "versions: $(pkg_versions)"
        svc_settled || die "$SERVICE does not run after the update to $_now; see its log"
      fi
      log "state: $(pkg_status)"
      pkg_versions ;;
    *) die "unknown action ${1:-}" ;;
  esac
}
