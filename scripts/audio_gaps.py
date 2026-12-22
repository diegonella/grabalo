#!/usr/bin/env python3
"""Busca huecos y solapes en las pistas de audio de un MP4/MOV.

Uso: scripts/audio_gaps.py archivo.mp4

Un paquete AAC dura 1024 muestras (≈21,3 ms a 48 kHz). Si entre dos paquetes
consecutivos falta tiempo, ahí se cortó el audio. Sale con código 1 si encuentra
huecos, para poder usarlo en una verificación automática.
"""
import subprocess
import sys

TOLERANCE = 0.002  # 2 ms: por debajo es redondeo del contenedor


def packets(path, stream):
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", f"a:{stream}",
         "-show_entries", "packet=pts_time,duration_time", "-of", "csv=p=0", path],
        capture_output=True, text=True, check=True).stdout
    return [tuple(map(float, l.split(",")[:2])) for l in out.splitlines() if l.strip()]


def stream_count(path):
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries",
         "stream=index", "-of", "csv=p=0", path],
        capture_output=True, text=True, check=True).stdout
    return len([l for l in out.splitlines() if l.strip()])


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    path, bad = sys.argv[1], False
    n = stream_count(path)
    if n == 0:
        print("sin pistas de audio")
        return
    for s in range(n):
        rows = packets(path, s)
        if len(rows) < 2:
            print(f"pista {s}: muy pocos paquetes ({len(rows)})")
            bad = True
            continue
        gaps, overlaps = [], []
        for (p0, d0), (p1, _) in zip(rows, rows[1:]):
            e = p1 - (p0 + d0)
            if e > TOLERANCE:
                gaps.append((p0 + d0, e))
            elif e < -TOLERANCE:
                overlaps.append((p1, -e))
        lost = sum(g for _, g in gaps)
        span = rows[-1][0] + rows[-1][1] - rows[0][0]
        print(f"pista {s}: {len(rows)} paquetes, {span:.2f} s | "
              f"huecos: {len(gaps)} ({lost * 1000:.0f} ms perdidos) | solapes: {len(overlaps)}")
        for t, g in sorted(gaps, key=lambda x: -x[1])[:5]:
            print(f"    hueco de {g * 1000:.0f} ms en t={t:.2f} s")
        bad |= bool(gaps or overlaps)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
