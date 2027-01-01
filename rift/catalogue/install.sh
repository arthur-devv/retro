#!/bin/sh
# Installs or updates the service on a Debian server: `sudo ./install.sh`.
# Asks for the GitHub token the first time and makes the key for the database.
set -eu
cd "$(dirname "$0")"
[ "$(id -u)" = 0 ] || { echo "Run it with sudo." >&2; exit 1; }
./rift-catalogue 2>/dev/null || [ $? = 2 ] || { echo "This build does not run on this system." >&2; exit 1; }

secrets=/etc/rift-catalogue
install -d -m 700 "$secrets"
if [ ! -s "$secrets/github-token" ]; then
  trap 'stty echo' EXIT INT TERM
  printf 'GitHub token, without any permissions: '
  stty -echo
  read -r value
  stty echo
  trap - EXIT INT TERM
  echo
  [ -n "$value" ] || { echo "Nothing was entered." >&2; exit 1; }
  (umask 077 && printf '%s' "$value" > "$secrets/github-token")
fi
# Made here, and it never leaves this server but to ask the database.
if [ ! -s "$secrets/catalogue-key" ]; then
  (umask 077 && od -An -N32 -tx1 /dev/urandom | tr -d ' \n' > "$secrets/catalogue-key")
fi

install -m 755 rift-catalogue /usr/local/bin/rift-catalogue.new
mv /usr/local/bin/rift-catalogue.new /usr/local/bin/rift-catalogue
install -m 644 rift-catalogue.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable rift-catalogue
systemctl restart rift-catalogue
echo "It runs. See what it does: sudo journalctl -fu rift-catalogue"

echo
echo "The database has to know this fingerprint of the key, which is not a secret:"
sha256sum < "$secrets/catalogue-key" | cut -d ' ' -f 1
