#!/bin/bash
# Riskprov för Mac-versionen (etapp 0): flytt och kopiering på en delad mapp
# från Samba, som i en NAS. Körs bara hos GitHub, på en tillfällig Mac.
set -u
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "Körs bara hos GitHub"; exit 1; }
HAR=$(cd "$(dirname "$0")" && pwd)
T=$(cd "$(mktemp -d /tmp/smbprov.XXXX)" && pwd -P); chmod 755 "$T"; cd "$T" || exit 1
curl -sSfL --retry 3 -o rclone.zip https://github.com/rclone/rclone/releases/download/v1.76.1/rclone-v1.76.1-osx-arm64.zip
echo "f8a11796fca19cf93e8f2ea9975c63ce976b48975af3f3ccf734441479eac292  rclone.zip" | shasum -a 256 -c - || exit 1
unzip -q rclone.zip
brew install --quiet samba >brew.txt 2>&1 &
swiftc -O -o filprov "$HAR/filprov.swift" 2>/dev/null &
wait
mkdir -p s d1 d2 d3 d4; chmod 777 d?
cat > smb.conf <<S
[global]
 smb ports = 4450
 bind interfaces only = yes
 interfaces = lo0
 private dir = $T/s
 lock directory = $T/s
 state directory = $T/s
 cache directory = $T/s
 pid directory = $T/s
 ncalrpc dir = $T/s
 log file = $T/s/logg
 log level = 3
 max log size = 0
 passdb backend = tdbsam:$T/s/p.tdb
 disable netbios = yes
 server role = standalone
 idmap config * : backend = tdb
 idmap config * : range = 100000-200000
 read only = no
[d1]
 path = $T/d1
[d2]
 path = $T/d2
 force user = $USER
 force group = staff
 nt acl support = no
[d3]
 path = $T/d3
 vfs objects = acl_xattr
 acl_xattr:ignore system acls = yes
[d4]
 path = $T/d4
 force user = root
 vfs objects = catia fruit streams_xattr
S
LOSEN=$(openssl rand -hex 12); echo "::add-mask::$LOSEN"
printf '%s\n%s\n' "$LOSEN" "$LOSEN" | sudo "$(brew --prefix samba)/bin/pdbedit" -s smb.conf -a -t -u "$USER" 2>&1 | grep -i "unix username"
sudo "$(brew --prefix samba)/sbin/samba-dot-org-smbd" -s smb.conf -D; sleep 2
mkdir kalla; echo bild > kalla/a.jpg; touch -t 201002061000 kalla/a.jpg
for d in d1 d2 d3 d4; do
  echo; echo "=== $d"; mkdir m$d
  mount_smbfs "//$USER:$LOSEN@127.0.0.1:4450/$d" "$T/m$d" || continue
  ls -lde m$d; touch m$d/x && echo "kan skriva" || continue
  ./filprov "$T/m$d/prov" 60
  for m in 1 2; do echo a.jpg | env -i rclone-*/rclone copy kalla m$d/r --backup-dir m$d/u --files-from-raw - --ignore-times --config= --retries=1 --transfers=1 --no-update-dir-modtime --local-no-clone 2>&1 | cut -c1-200; done
  find m$d/r m$d/u -type f -exec stat -f '%N %Sm' {} \;
done
echo; echo "=== logg"; sudo grep -iE "denied|failed|error|NT_STATUS_(ACC|INV|UNS)" s/logg* | sort | uniq -c | sort -rn | cut -c1-220 | head -30
for d in d1 d2 d3 d4; do umount m$d 2>/dev/null; done; sudo pkill -f samba-dot-org; exit 0
