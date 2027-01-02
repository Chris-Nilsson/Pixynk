#!/bin/bash
# Pixynks kopieringsprov mot en nätverksmapp. Körs av Christian själv på sin
# Mac, mot en ny tom mapp som han har skapat på NAS:en.
#
#   bash kor.sh "/Volumes/<delning>/<ny tom mapp>"
#
# Provet skapar bara påhittade filer i undermappar som heter bildsynk-test-*,
# i den angivna mappen, och tar bort dem efter varje prov. Det läser och
# ändrar inget annat, och ansluter inte till internet.
set -u
HAR=$(cd "$(dirname "$0")" && pwd)
MAPP=${1:-}
[ -n "$MAPP" ] || { echo "Ange provmappen: bash kor.sh \"/Volumes/<delning>/<mapp>\""; exit 1; }
[ -d "$MAPP" ] || { echo "Mappen finns inte: $MAPP"; exit 1; }
MAPP=$(cd "$MAPP" && pwd -P)
if [ -n "$(ls -A "$MAPP" | grep -v '^\.DS_Store$')" ]; then
  echo "Mappen är inte tom. Skapa en ny tom mapp för provet."; exit 1
fi
KALLA=$(df "$MAPP" | tail -1 | awk '{print $1}')
case "$KALLA" in
  //*) ;;
  *) echo "Mappen ligger inte på en nätverksdelning ($KALLA). Välj en mapp på NAS:en."; exit 1 ;;
esac

LOGG="$HAR/resultat.txt"
{
  echo "Pixynk nätverksprov $(date '+%Y-%m-%d %H:%M')"
  echo "macOS $(sw_vers -productVersion), $(uname -m)"
  echo "Delning: ${KALLA#*@}"
  mount | grep -F "$KALLA" | sed 's/^[^ ]*@/…@/'
} > "$LOGG"

UTAN=(--skip lank --skip last --skip slutar_svara --skip som_inte_gar_att_flytta
      --skip byta_tillbaka --skip sista_kopian --skip natverket --skip macfiler_foljer_med)
# kopiera körs först ett prov i taget och sedan fyra samtidigt, för att se om
# felen bara kommer när flera prov skriver i nätverksmappen samtidigt.
for steg in "karna 4" "kopiera 1" "kopiera 4"; do
  set -- $steg
  echo "== $1, $2 samtidigt" | tee -a "$LOGG"
  env -i HOME="$HOME" PATH=/usr/bin:/bin TMPDIR="$MAPP" \
    BILDSYNK_RCLONE="$HAR" \
    "$HAR/prov/$1" --test-threads=$2 "${UTAN[@]}" >> "$LOGG" 2>&1
  grep -E "^test result" "$LOGG" | tail -1
done

echo "== Mätning" | tee -a "$LOGG"
env -i HOME="$HOME" PATH=/usr/bin:/bin TMPDIR="$MAPP" BILDSYNK_RCLONE="$HAR" \
  "$HAR/prov/kopiera" --ignored --exact prov_papperskorg::nas_diagnos --nocapture >> "$LOGG" 2>&1

echo "== Kvar i provmappen efteråt:" >> "$LOGG"
ls -A "$MAPP" >> "$LOGG"
echo
echo "Klart. Resultatet finns i $LOGG"
echo "Skicka den filen till Claude. Provmappen kan du radera när du vill."
