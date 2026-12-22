#!/usr/bin/env bash
# Mide CPU y memoria de un proceso mientras graba. Uso:
#   scripts/bench.sh <pid | nombre-exacto> [segundos=20]
# Muestrea cada segundo con `ps` y reporta promedio y pico.
# %CPU de ps = porcentaje de UN núcleo (100 = un núcleo completo).
set -euo pipefail
target="${1:?uso: bench.sh <pid|nombre> [segundos]}"
secs="${2:-20}"

pids() { if [[ "$target" =~ ^[0-9]+$ ]]; then echo "$target"; else pgrep -x "$target" || true; fi; }

samples=()
for _ in $(seq "$secs"); do
  p="$(pids | tr '\n' ',' | sed 's/,$//')"
  [[ -z "$p" ]] && { echo "no encuentro el proceso '$target'" >&2; exit 1; }
  # suma de todos los procesos que matchean (apps con helpers)
  line="$(ps -o %cpu=,rss= -p "$p" | awk '{c+=$1; r+=$2} END {printf "%.1f %d", c, r/1024}')"
  samples+=("$line")
  sleep 1
done
printf '%s\n' "${samples[@]}" | awk '
  {c+=$1; if($1>cm)cm=$1; r+=$2; if($2>rm)rm=$2; n++}
  END {printf "muestras=%d  CPU prom=%.1f%% pico=%.1f%%  RAM prom=%.0f MB pico=%.0f MB\n", n, c/n, cm, r/n, rm}'
