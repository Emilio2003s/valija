#!/usr/bin/env bash
# End-to-end test without Tor (fast, for every push): a mailbox listens on a local
# port, a source sends cleaned and encrypted files to it, the newsroom reads and
# replies, and the source reads the reply. exiftool checks what arrived.
set -euo pipefail
cd "$(dirname "$0")/.."
V=${VALIJA_BIN:-target/debug/valija}
FIX=${FIXTURES:-../sinrastro/tests/fixtures}
W=$(mktemp -d)
export VALIJA_CLAVE="frase de acceso de prueba larga"
cleanup() { [ -n "${SRV:-}" ] && kill "$SRV" 2>/dev/null || true; rm -rf "$W"; }
trap cleanup EXIT

$V buzon crear --dir "$W/buzon" --nombre "Diario de Prueba" >/dev/null
$V buzon abrir --dir "$W/buzon" --local 127.0.0.1:0 > "$W/srv.log" 2>&1 &
SRV=$!
for _ in $(seq 1 50); do grep -q '^LOCAL' "$W/srv.log" && break; sleep 0.1; done
ADDR=$(grep '^LOCAL' "$W/srv.log" | cut -d' ' -f2)

$V --sin-tor "$ADDR" enviar --a "$ADDR" --mensaje "Prueba local" --nombres-neutros "$FIX/photo.jpg" "$FIX/document.pdf" "$FIX/letter.docx" | tee "$W/send.log"
FRASE=$(grep '^FRASE' "$W/send.log" | cut -d' ' -f2-)

# What the mailbox keeps on disk must not be readable.
for f in "$W/buzon/inbox"/*; do
  if grep -q -a -e 'María' -e 'ACME' -e 'Prueba local' "$f"; then echo "FAIL: $f is readable on disk"; exit 1; fi
done

$V buzon leer --dir "$W/buzon" --salida "$W/recibido"
ID=$(ls "$W/recibido" | head -1)
for f in "$W/recibido/$ID"/*; do
  case "$f" in *.txt) continue ;; esac
  if grep -q -a -e 'María' -e 'ACME' -e 'Cuenca' "$f"; then echo "FAIL: $f still identifies the author"; exit 1; fi
  if command -v exiftool >/dev/null; then
    out=$(exiftool -s -s -s -GPSPosition -Author -Creator -Artist -Make -Model -SerialNumber -LastModifiedBy "$f" || true)
    [ -z "$out" ] || { echo "FAIL: exiftool still finds in $f:"; echo "$out"; exit 1; }
  fi
done
case "$(ls "$W/recibido/$ID")" in *archivo-1*) ;; *) echo "FAIL: names were not neutralised"; exit 1 ;; esac

$V buzon responder --dir "$W/buzon" --id "$ID" --texto "Recibido"
$V --sin-tor "$ADDR" respuestas --a "$ADDR" --frase "$FRASE" | tee "$W/replies.log"
grep -q 'RESPUESTA Recibido' "$W/replies.log" || { echo "FAIL: reply not received"; exit 1; }
# Another codename must not see it.
$V --sin-tor "$ADDR" respuestas --a "$ADDR" --frase "ábaco ábaco ábaco ábaco ábaco ábaco ábaco" | grep -q RESPUESTA && { echo "FAIL: another codename read the reply"; exit 1; }
echo "PASS: local end to end"
