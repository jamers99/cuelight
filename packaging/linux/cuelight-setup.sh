#!/bin/sh
# Cuelight's one-time setup on Linux, run as root by `cuelight install` (and
# undone by `cuelight uninstall`), which pipes this file to `sudo sh -s`:
#
#   sh cuelight-setup.sh install ufw|firewalld|none
#   sh cuelight-setup.sh uninstall
#
# 1. A udev rule so whoever is signed in can open the ENTTEC DMX USB Pro
#    without joining the uucp group (dialout on Debian).
# 2. TCP 7700 open in the firewall the app found (`linux_firewall` in
#    crates/server/src/remote.rs), so phones and tablets can join.
#
# The firewall step notes what it did in $note. The app reads that note so the
# Connect panel doesn't send you to open a port that's already open, and
# installing again leaves a port someone closed on purpose closed. Uninstall
# undoes what the note says.

PATH=/usr/sbin:/usr/bin:/sbin:/bin:$PATH
rule=/etc/udev/rules.d/70-cuelight-enttec.rules
note=/var/lib/cuelight-firewall
port=7700/tcp

reload_udev() {
  udevadm control --reload-rules 2>/dev/null
  udevadm trigger --subsystem-match=tty 2>/dev/null
  return 0
}

install_rule() {
  # Linux's ftdi_sio driver shows the box as /dev/ttyUSBn, owned by root:uucp.
  # TAG+="uaccess" asks systemd-logind to give whoever is signed in at the
  # screen access to it, as it does for the sound card. That happens in
  # 73-seat-late.rules, so this file's number has to be lower than 73.
  # ID_MM_DEVICE_IGNORE keeps ModemManager from probing the box. (QLC+'s own
  # rule only opens the raw USB device it uses through libftdi.)
  mkdir -p "${rule%/*}" || exit 1
  cat >"$rule" <<'EOF' || exit 1
# Cuelight: let the person signed in use the ENTTEC DMX USB Pro.
SUBSYSTEM=="tty", ATTRS{idVendor}=="0403", ATTRS{idProduct}=="6001", ATTRS{manufacturer}=="ENTTEC", TAG+="uaccess", ENV{ID_MM_DEVICE_IGNORE}="1"
SUBSYSTEM=="tty", ATTRS{idVendor}=="0403", ATTRS{idProduct}=="6001", ATTRS{product}=="DMX USB PRO", TAG+="uaccess", ENV{ID_MM_DEVICE_IGNORE}="1"
EOF
  reload_udev
  echo "The ENTTEC can be used without joining a group (plug it in again if it's in)."
}

open_port() {
  [ -e "$note" ] && return 0
  did=
  case "$1" in
    # Works while ufw is off too: the rule is kept for when it's turned on.
    ufw) ufw allow "$port" comment Cuelight >/dev/null && did=ufw ;;
    # The plain port in the default zone, both saved and live. Not a
    # --reload, which would drop anyone's runtime-only rules.
    firewalld)
      zone=$(firewall-cmd --get-default-zone) &&
        firewall-cmd --permanent --zone="$zone" --add-port="$port" >/dev/null &&
        firewall-cmd --zone="$zone" --add-port="$port" >/dev/null &&
        did="firewalld $zone"
      ;;
  esac
  if [ -n "$did" ]; then
    echo "$did" >"$note"
    echo "Phones can reach this computer on port $port ($did)."
  else
    echo "No firewall changed. If phones can't join, the Connect panel says what to do."
  fi
}

close_port() {
  [ -e "$note" ] || return 0
  read -r tool zone <"$note"
  case "$tool" in
    ufw) ufw delete allow "$port" >/dev/null ;;
    firewalld)
      firewall-cmd --permanent --zone="$zone" --remove-port="$port" >/dev/null
      firewall-cmd --zone="$zone" --remove-port="$port" >/dev/null
      ;;
  esac
  rm -f "$note"
}

case "$1" in
  install)
    install_rule
    open_port "$2"
    ;;
  uninstall)
    close_port
    rm -f "$rule"
    reload_udev
    ;;
  *)
    echo "Usage: $0 install ufw|firewalld|none, or $0 uninstall" >&2
    exit 64
    ;;
esac
