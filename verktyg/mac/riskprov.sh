#!/bin/bash
# Riskprov för Mac-versionen (etapp 0). Körs bara hos GitHub, på en tillfällig
# Mac: provet installerar Samba och ffmpeg och ansluter diskar.
set -u
DEL="${1:-alla}" # "nat" hoppar över det som inte rör diskar och nätverk
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "Körs bara hos GitHub"; exit 1; }
HAR=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d "$RUNNER_TEMP/prov.XXXX"); cd "$T" || exit 1
rubrik() { echo; echo "=== $*"; }
hamta() { curl -sSfL --retry 3 -o "$2" "$1" && echo "$3  $2" | shasum -a 256 -c - || exit 1; }

rubrik System
sw_vers; uname -m; ls -l /usr/bin/perl; /usr/bin/perl -v | sed -n 2p

rubrik Hämtar
hamta https://github.com/rclone/rclone/releases/download/v1.76.1/rclone-v1.76.1-osx-arm64.zip rclone.zip f8a11796fca19cf93e8f2ea9975c63ce976b48975af3f3ccf734441479eac292
hamta https://sourceforge.net/projects/exiftool/files/Image-ExifTool-13.68.tar.gz/download et.tgz 5924f8d1c12f1ac2327eaa0fc59516506d3ae14fdaf5e691b025a0946c2453ef
unzip -q rclone.zip; tar xzf et.tgz
RCLONE="$T/rclone-v1.76.1-osx-arm64/rclone"; ET="$T/Image-ExifTool-13.68"
PAKET=samba; [ "$DEL" = alla ] && PAKET="samba ffmpeg"
brew install --quiet $PAKET >brew.txt 2>&1 &
for f in filprov bildprov natprov; do (swiftc -O -o $f "$HAR/$f.swift" 2>$f.txt || grep error $f.txt) & done
wait

rubrik "Filprov på APFS"
./filprov "$T/apfs"

rubrik "Filprov på exFAT och FAT32"
hdiutil create -quiet -size 200m -fs ExFAT -volname PROVEX ex.dmg && hdiutil attach -quiet ex.dmg
./filprov /Volumes/PROVEX/prov
hdiutil create -quiet -size 200m -fs "MS-DOS FAT32" -volname PROVFAT fat.dmg && hdiutil attach -quiet fat.dmg
./filprov /Volumes/PROVFAT/prov 20

rubrik "Samba som en NAS"
SMBD=$(ls "$(brew --prefix)"/sbin/samba-dot-org-smbd "$(brew --prefix)"/sbin/smbd "$(brew --prefix samba)"/sbin/*smbd 2>/dev/null | head -1)
PDB=$(ls "$(brew --prefix samba)"/bin/pdbedit 2>/dev/null); echo "$SMBD"; "$SMBD" --version
mkdir -p smb/{vanlig,fruit,s}
cat > smb/smb.conf <<S
[global]
 smb ports = 4450
 bind interfaces only = yes
 interfaces = lo0
 private dir = $T/smb/s
 lock directory = $T/smb/s
 state directory = $T/smb/s
 cache directory = $T/smb/s
 pid directory = $T/smb/s
 ncalrpc dir = $T/smb/s
 log file = $T/smb/s/logg
 log level = 1
 force user = $USER
 passdb backend = tdbsam:$T/smb/s/p.tdb
 disable netbios = yes
 server role = standalone
[vanlig]
 path = $T/smb/vanlig
 read only = no
[fruit]
 path = $T/smb/fruit
 read only = no
 vfs objects = catia fruit streams_xattr
S
LOSEN=$(openssl rand -hex 12); echo "::add-mask::$LOSEN"
printf '%s\n%s\n' "$LOSEN" "$LOSEN" | "$PDB" -s smb/smb.conf -a -t -u "$USER" >pdb.txt 2>&1 || tail -5 pdb.txt
# Som root, precis som i en NAS. Annars får den inte byta användare.
sudo "$SMBD" -s smb/smb.conf -D; sleep 3; nc -z 127.0.0.1 4450 && echo "samba svarar"
for d in vanlig fruit; do
  rubrik "Filprov på nätverksmapp ($d)"
  mkdir -p m-$d; mount_smbfs "//$USER:$LOSEN@127.0.0.1:4450/$d" "$T/m-$d" && ./filprov "$T/m-$d/prov" 60 2>&1 | grep -v "^[0-9]* "
done
sudo tail -15 smb/s/logg

rubrik "rclone: signatur, etiketter och resursdel"
codesign -dv "$RCLONE" 2>&1 | grep -E "Signature|Authority|TeamId|flags"
mkdir -p kalla
for f in ren etikett resurs; do echo bild > kalla/$f.jpg; done
xattr -wx com.apple.metadata:_kMDItemUserTags "$(printf '["Röd\\n6"]' | plutil -convert binary1 -o - - | xxd -p | tr -d '\n')" kalla/etikett.jpg
xattr -wx com.apple.ResourceFork 0102 kalla/resurs.jpg
touch -t 201002061000 kalla/*.jpg
for mal in "$T/rmal" /Volumes/PROVEX/rmal "$T/m-vanlig/rmal" "$T/m-fruit/rmal"; do for m in "" "--local-no-clone" "--local-no-clone --metadata"; do
  t="$mal${m// /}"; echo "-- $(echo "$mal" | sed "s|$T/||") ${m:-utan tillval}"
  ls kalla | env -i "$RCLONE" copy "$T/kalla" "$t" --backup-dir "$t-undan" --files-from-raw - --ignore-times --config= --retries=1 --transfers=1 --no-update-dir-modtime $m 2>&1 | sed -E 's/^[^ ]+ [^ ]+ //; s|/[^ ]*/||g' | cut -c1-150 | head -4
  for f in ren etikett resurs; do [ -f "$t/$f.jpg" ] && echo "$f: $(stat -f %Sm -t %Y-%m-%d "$t/$f.jpg") $(xattr "$t/$f.jpg" | tr '\n' ' ')"; done
done; done
echo "filer på exFAT-disken:"; find /Volumes/PROVEX/rmal* -type f

rubrik "Anslutning utan fönster"
fran() { for m in "$T/m-vanlig" "$T/m-fruit" /Volumes/vanlig*; do umount "$m" 2>/dev/null; done; sleep 2; }
nat() { perl -e 'alarm 30; exec @ARGV' ./natprov "$@"; }
fran; echo "med lösenord:"; nat "smb://127.0.0.1:4450/vanlig" "$USER" "$LOSEN"
echo "redan ansluten:"; nat "smb://$USER@127.0.0.1:4450/vanlig" "$USER" "$LOSEN"
fran; echo "utan lösenord:"; nat "smb://$USER@127.0.0.1:4450/vanlig"
fran; echo "fel lösenord:"; nat "smb://127.0.0.1:4450/vanlig" "$USER" fel
security add-internet-password -a "$USER" -s 127.0.0.1 -P 4450 -r "smb " -w "$LOSEN" -A
fran; echo "med lösenord i Nyckelhanteraren:"; nat "smb://$USER@127.0.0.1:4450/vanlig"
fran; sudo pkill -f samba-dot-org-smbd; echo "servern borta:"; time nat "smb://127.0.0.1:4450/vanlig" "$USER" "$LOSEN"

if [ "$DEL" = alla ]; then
rubrik "ExifTool med macOS Perl"
et() { env -i /usr/bin/perl "$ET/exiftool" "$@"; }
et -config "" -ver
for f in Canon.jpg CanonRaw.cr2 CanonRaw.crw FujiFilm.raf Nikon.jpg DNG.dng; do
  [ -f "$ET/t/images/$f" ] && echo "$f: $(et -config "" -s3 -f -api ImageHashType=SHA256 -DateTimeOriginal -Model -ImageDataHash - < "$ET/t/images/$f" | tr '\n' '|')"
done

rubrik "Bilder och film"
B="$HAR/../../crates/testdata/bilder"; mkdir film
sips -s format heic "$B/monster1.jpg" --out film/ny.heic >/dev/null 2>&1
sips -s format psd "$B/monster1.jpg" --out film/ny.psd >/dev/null 2>&1
/usr/bin/python3 -I - film/tiff16.tif <<'P'
import struct, sys
b = b"".join(struct.pack(">3H", i * 600, 30000, 65535 - i * 600) for i in range(100))
f = [(256,3,1,10<<16),(257,3,1,10<<16),(258,3,3,170),(259,3,1,1<<16),(262,3,1,2<<16),(273,4,1,176),(277,3,1,3<<16),(278,3,1,10<<16),(279,4,1,600)]
d = b"MM\0*" + struct.pack(">IH", 8, len(f)) + b"".join(struct.pack(">HHII", *r) for r in f) + struct.pack(">I", 0)
d = d.ljust(170, b"\0") + struct.pack(">3H", 16, 16, 16) + b
open(sys.argv[1], "wb").write(d)
P
g() { ffmpeg -v error -f lavfi -i testsrc=d=2:s=320x240:r=25 "$@" 2>&1 | head -2; }
g -c:v libx264 -pix_fmt yuv420p film/h264.mp4; g -c:v libx265 -tag:v hvc1 -pix_fmt yuv420p film/hevc.mov
g -c:v mjpeg -pix_fmt yuvj420p film/mjpeg.avi; g -c:v libx264 -pix_fmt yuv420p film/h264.avi
g -c:v mpeg4 -vtag XVID film/xvid.avi; g -c:v msmpeg4v2 film/msmpeg4.avi; g -c:v wmv2 film/wmv2.wmv; g -c:v mpeg4 film/mpeg4.3gp
ffmpeg -v error -i "$B/monster1.jpg" film/ny.webp; ffmpeg -v error -i "$B/monster1.jpg" -c:v libsvtav1 film/ny.avif 2>/dev/null
./bildprov "$B"/*.{jpg,mov,avi} film/* "$ET"/t/images/{CanonRaw.cr2,DNG.dng} 2>&1

rubrik "launchd"
A="$HOME/Library/LaunchAgents/se.pixynk.prov.plist"; mkdir -p "$(dirname "$A")"
M=$(date -v+2M +%M); H=$(date -v+2M +%H); D=$(( $(date -v+2M +%u) % 7 ))
cat > "$A" <<S
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>se.pixynk.prov</string>
<key>ProgramArguments</key><array><string>/bin/sh</string><string>-c</string><string>date +%H:%M:%S >> $T/kord.txt</string></array>
<key>RunAtLoad</key><true/>
<key>StartCalendarInterval</key><array><dict><key>Weekday</key><integer>$D</integer><key>Hour</key><integer>$((10#$H))</integer><key>Minute</key><integer>$((10#$M))</integer></dict></array>
</dict></plist>
S
launchctl bootstrap "gui/$(id -u)" "$A"; echo "bootstrap: $?, planerad $H:$M"
sleep 150; echo "kördes: $(tr '\n' ' ' < kord.txt)"
launchctl bootout "gui/$(id -u)/se.pixynk.prov"; echo "bootout: $?"

fi

rubrik Städar
umount "$T/m-fruit" /Volumes/vanlig 2>/dev/null; hdiutil detach -quiet /Volumes/PROVEX; hdiutil detach -quiet /Volumes/PROVFAT
exit 0
