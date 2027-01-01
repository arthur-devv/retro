#!/bin/sh
# Installs or updates the service on a Debian server: `sudo ./install.sh`.
# Asks for the two secrets the first time. Nothing is shown or kept elsewhere.
set -eu
cd "$(dirname "$0")"
[ "$(id -u)" = 0 ] || { echo "Run it with sudo." >&2; exit 1; }
./rift-catalogue 2>/dev/null || [ $? = 2 ] || { echo "This build does not run on this system." >&2; exit 1; }

secrets=/etc/rift-catalogue
install -d -m 700 "$secrets"
ask() {
  [ -s "$secrets/$1" ] && return
  trap 'stty echo' EXIT INT TERM
  printf '%s: ' "$2"
  stty -echo
  read -r value
  stty echo
  trap - EXIT INT TERM
  echo
  [ -n "$value" ] || { echo "Nothing was entered." >&2; exit 1; }
  (umask 077 && printf '%s' "$value" > "$secrets/$1")
}
ask github-token "GitHub token, without any permissions"
ask supabase-secret-key "Supabase secret key (sb_secret_…)"

install -m 755 rift-catalogue /usr/local/bin/rift-catalogue.new
mv /usr/local/bin/rift-catalogue.new /usr/local/bin/rift-catalogue
install -m 644 rift-catalogue.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable rift-catalogue
systemctl restart rift-catalogue
echo "It runs. See what it does: journalctl -fu rift-catalogue"
