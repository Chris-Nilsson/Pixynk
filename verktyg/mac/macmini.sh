#!/bin/bash
# Riskprov för Mac-versionen (etapp 0) på en riktig Mac mot en riktig NAS.
# Argument: en ansluten nätverksmapp, till exempel /Volumes/namn.
#
# Hämtar och installerar inget. Skapar en ny egen mapp med påhittade filer och
# arbetar bara i den. Mappen tas inte bort, det gör användaren själv.
set -u
HAR=$(cd "$(dirname "$0")" && pwd)
NAS=${1:?Ange en ansluten nätverksmapp}
mount | grep -qF " on $NAS (smbfs" || { echo "$NAS är inte en ansluten SMB-mapp"; exit 1; }
sw_vers -productVersion; uname -m
/usr/bin/perl -MDigest::SHA -MCompress::Zlib -e 'print "perl $]\n"'
T=$(mktemp -d); M=$(mktemp -d "$NAS/pixynk-prov-XXXXXX") || exit 1
swiftc -O -o "$T/filprov" "$HAR/filprov.swift" || exit 1
echo "=== filprov på NAS:en"; "$T/filprov" "$M/a" 40
echo "=== etiketter på NAS:en"
echo bild > "$M/e.jpg"
xattr -w com.apple.metadata:prov hej "$M/e.jpg" && xattr "$M/e.jpg"
touch -t 201002061000.07 "$M/e.jpg"; stat -f '%Fm' "$M/e.jpg"
echo "Klart. Provmappen finns kvar: $M"
