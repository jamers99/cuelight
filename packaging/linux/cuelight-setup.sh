#!/bin/sh
# Cuelight's one-time setup on Linux, run as root by `cuelight install` (and
# undone by `cuelight uninstall`). The program carries this file inside it and
# pipes it to `sudo sh -s`; the rest of the install needs no root.
#
#   sh cuelight-setup.sh install
#   sh cuelight-setup.sh uninstall
#
# 1. A udev rule so whoever is signed in can open the ENTTEC DMX USB Pro
#    without joining the uucp group (dialout on Debian).
# 2. TCP 7700 open in ufw or firewalld, so phones and tablets can join.
#
# The firewall step notes what it did in /var/lib/cuelight/firewall. The app
# reads that note so the Connect panel doesn't send you to open a port that's
# already open, and installing again leaves a port someone closed on purpose
# closed. Uninstall undoes what the note says.

PATH=/usr/sbin:/usr/bin:/sbin:/bin:$PATH
rule=/etc/udev/rules.d/70-cuelight-enttec.rules
profile=/etc/ufw/applications.d/cuelight
note=/var/lib/cuelight/firewall
port=7700/tcp

has() { command -v "$1" >/dev/null 2>&1; }
ufw_on() { grep -qx 'ENABLED=yes' /etc/ufw/ufw.conf 2>/dev/null; }
firewalld_on() { firewall-cmd --state >/dev/null 2>&1; }

reload_udev() {
  udevadm control --reload-rules 2>/dev/null
  udevadm trigger --subsystem-match=tty 2>/dev/null
}

install_rule() {
  # Linux's ftdi_sio driver shows the box as /dev/ttyUSBn, owned by root:uucp.
  # TAG+="uaccess" asks systemd-logind to give whoever is signed in at the
  # screen access to it, as it does for the sound card. That happens in
  # 73-seat-late.rules, so this file's number has to be lower than 73.
  # ID_MM_DEVICE_IGNORE keeps ModemManager from probing the box. (QLC+'s own
  # rule only opens the raw USB device it uses through libftdi.)
  mkdir -p "${rule%/*}"
  cat >"$rule" <<'EOF'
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
  # ufw if it's on, or if it's the only firewall here (a rule added while ufw
  # is off is kept for when it's turned on). The same choice as
  # `linux_firewall` in crates/server/src/remote.rs.
  if has ufw && { ufw_on || ! has firewall-cmd; }; then
    mkdir -p "${profile%/*}"
    cat >"$profile" <<'EOF'
[Cuelight]
title=Cuelight
description=Phones and tablets controlling the lights
ports=7700/tcp
EOF
    ufw allow Cuelight >/dev/null 2>&1 && did=ufw
  elif has firewall-cmd && firewalld_on; then
    # The plain port, not a service: a service needs a --reload, which drops
    # anyone's runtime-only rules.
    zone=$(firewall-cmd --get-default-zone 2>/dev/null)
    [ -n "$zone" ] &&
      firewall-cmd --permanent --zone="$zone" --add-port="$port" >/dev/null 2>&1 &&
      firewall-cmd --zone="$zone" --add-port="$port" >/dev/null 2>&1 &&
      did="firewalld $zone"
  fi
  if [ -n "$did" ]; then
    mkdir -p "${note%/*}" && echo "$did" >"$note" && chmod 644 "$note"
    echo "Phones can reach this computer on port 7700 ($did)."
  else
    echo "No firewall changed (none found, or it's off). The Connect panel says what to do if phones can't join."
  fi
}

close_port() {
  [ -e "$note" ] || return 0
  read -r tool zone <"$note"
  case "$tool" in
    ufw) ufw delete allow Cuelight >/dev/null 2>&1 ;;
    firewalld)
      firewall-cmd --permanent --zone="$zone" --remove-port="$port" >/dev/null 2>&1
      firewall-cmd --zone="$zone" --remove-port="$port" >/dev/null 2>&1
      ;;
  esac
  rm -f "$note"
  rmdir "${note%/*}" 2>/dev/null
}

case "$1" in
  install)
    install_rule
    open_port
    ;;
  uninstall)
    close_port
    rm -f "$rule" "$profile"
    reload_udev
    ;;
  *)
    echo "Usage: $0 install|uninstall" >&2
    exit 64
    ;;
esac
