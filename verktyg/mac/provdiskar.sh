#!/bin/bash
# Gör en nätverksmapp (Samba) och en exFAT-disk att prova på. Körs bara hos
# GitHub, på en tillfällig Mac.
set -eu
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "Körs bara hos GitHub"; exit 1; }

hdiutil create -quiet -size 2g -fs ExFAT -volname PROV -type SPARSE "$RUNNER_TEMP/exfat"
hdiutil attach -quiet "$RUNNER_TEMP/exfat.sparseimage"
mkdir /Volumes/PROV/annan

T=$(cd "$RUNNER_TEMP" && pwd -P)
mkdir -p "$T/samba" "$T/delad/prov" "$T/nas"
brew install --quiet samba >"$T/brew.txt" 2>&1 || { tail -20 "$T/brew.txt"; exit 1; }
cat > "$T/smb.conf" <<S
[global]
 smb ports = 4450
 bind interfaces only = yes
 interfaces = lo0
 private dir = $T/samba
 lock directory = $T/samba
 state directory = $T/samba
 cache directory = $T/samba
 pid directory = $T/samba
 ncalrpc dir = $T/samba
 log file = $T/samba/logg
 passdb backend = tdbsam:$T/samba/p.tdb
 disable netbios = yes
 server role = standalone
 idmap config * : backend = tdb
 idmap config * : range = 100000-200000
 read only = no
[bildsynkprov]
 path = $T/delad
 force user = root
 vfs objects = catia fruit streams_xattr
S
LOSEN=$(openssl rand -hex 12); echo "::add-mask::$LOSEN"
printf '%s\n%s\n' "$LOSEN" "$LOSEN" | sudo "$(brew --prefix samba)/bin/pdbedit" -s "$T/smb.conf" -a -t -u "$USER" >/dev/null
sudo "$(brew --prefix samba)/sbin/samba-dot-org-smbd" -s "$T/smb.conf" -D
sleep 2
mount_smbfs "//$USER:$LOSEN@127.0.0.1:4450/bildsynkprov" "$T/nas"
printf gammal > "$T/nas/olika.jpg"
mount | grep -E "PROV|bildsynkprov"
{ echo "BILDSYNK_DELNING=$T/nas"; echo "BILDSYNK_ANNAN_DISK=/Volumes/PROV/annan"; } >> "$GITHUB_ENV"
