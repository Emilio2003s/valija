#!/usr/bin/env bash
# Real end-to-end test over the Tor network: hosts a mailbox as an onion service,
# sends a cleaned and encrypted package to it through Tor, reads it, answers, and
# reads the answer with the codename. Needs internet access. Takes a few minutes.
set -euo pipefail
cd "$(dirname "$0")/.."
V=${VALIJA_BIN:-target/debug/valija}
W=$(mktemp -d)
export VALIJA_CLAVE="frase de acceso de prueba larga"
FIX=${FIXTURES:-../sinrastro/tests/fixtures}
cleanup() { [ -n "${SRV:-}" ] && kill "$SRV" 2>/dev/null || true; rm -rf "$W"; }
trap cleanup EXIT

$V buzon crear --dir "$W/buzon" --nombre "Diario de Prueba"
$V --tor-dir "$W/tor-buzon" buzon abrir --dir "$W/buzon" > "$W/srv.log" 2>&1 &
SRV=$!
for i in $(seq 1 300); do grep -q '^CODIGO' "$W/srv.log" && break; sleep 1; done
grep -q '^CODIGO' "$W/srv.log" || { cat "$W/srv.log"; echo "FAIL: onion service did not start"; exit 1; }
ONION=$(grep '^DIRECCION' "$W/srv.log" | cut -d' ' -f2)
CODE=$(grep '^CODIGO' "$W/srv.log" | cut -d' ' -f2)
echo "mailbox: $ONION  code: $CODE  (after ${i}s)"

ok=0
for attempt in 1 2 3 4 5 6; do
  if $V --tor-dir "$W/tor-fuente" enviar --a "$ONION" --codigo "$CODE" --mensaje "Prueba por Tor" --nombres-neutros "$FIX/photo.jpg" "$FIX/document.pdf" > "$W/send.log" 2>&1; then ok=1; break; fi
  echo "attempt $attempt failed (descriptor may not be published yet):"; tail -2 "$W/send.log"; sleep 20
done
[ $ok = 1 ] || { cat "$W/send.log"; echo "FAIL: could not send"; exit 1; }
cat "$W/send.log"
FRASE=$(grep '^FRASE' "$W/send.log" | cut -d' ' -f2-)

$V buzon leer --dir "$W/buzon" --salida "$W/recibido"
ID=$(ls "$W/recibido" | head -1)
for f in "$W/recibido/$ID"/*; do
  if grep -q -a -e 'María' -e 'ACME' -e 'Cuenca' "$f"; then echo "FAIL: $f still identifies the author"; exit 1; fi
done
$V buzon responder --dir "$W/buzon" --id "$ID" --texto "Recibido por Tor"
$V --tor-dir "$W/tor-fuente" respuestas --a "$ONION" --frase "$FRASE" | tee "$W/replies.log"
grep -q 'RESPUESTA Recibido por Tor' "$W/replies.log" || { echo "FAIL: reply not received"; exit 1; }

# A wrong verification code must stop the send before anything leaves.
if $V --tor-dir "$W/tor-fuente" enviar --a "$ONION" --codigo "ábaco-ábaco-ábaco-ábaco-ábaco-ábaco-ábaco-ábaco" --mensaje x > "$W/bad.log" 2>&1; then
  echo "FAIL: sent despite a wrong verification code"; exit 1
fi
grep -q "does not match" "$W/bad.log" || { cat "$W/bad.log"; exit 1; }
[ "$(ls "$W/buzon/inbox" | wc -l | tr -d ' ')" = 1 ] || { echo "FAIL: something arrived with a wrong code"; exit 1; }
echo "PASS: end to end over the Tor network"
