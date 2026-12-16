#!/usr/bin/env python3
"""Find which sounds play in a recording, when, and how loud.

  match-sound.py CAPTURE.wav REF.wav... [--min SHARE]

CAPTURE is a recording of a VM's sound output (dev/vm/ctl record, dev/vm/xp.sh record); each
REF is a sound that may be in it, such as extracted/share/sounds/winxp/stereo/*.wav. Prints a
line for each REF that plays, in order of when it starts:

  12.345s  system-bootup  found 18/19  gain -0.2 dB

QEMU's capture drops and repeats bits of sound now and then, so a REF is matched as quarter
seconds, each on its own: found counts those that are in CAPTURE, the waveform unchanged
(normalized cross-correlation of the mono mixes at least 0.9). The time is when the REF starts
(the median of its found quarters' starts, less their place in REF); gain how much louder it
plays than the file (0 dB: unchanged). A REF is reported once, so record one event at a time.
REFs with less than --min (default 0.5) of their quarters found are left out. Reads PCM only
(skips ADPCM files). Needs numpy (nix develop).
"""

import os
import sys
import wave

import numpy as np


def load(path):
    """Mono float samples and their rate. 8- and 16-bit PCM, any channel count."""
    with wave.open(path) as w:
        rate, width, channels = w.getframerate(), w.getsampwidth(), w.getnchannels()
        data = w.readframes(w.getnframes())
    if width == 1:
        x = np.frombuffer(data, np.uint8).astype(np.float64) - 128
        x /= 128
    elif width == 2:
        x = np.frombuffer(data, "<i2").astype(np.float64) / 32768
    else:
        sys.exit(f"{path}: {8 * width}-bit samples unsupported")
    return x.reshape(-1, channels).mean(axis=1), rate


def resample(x, rate, to):
    if rate == to:
        return x
    n = round(len(x) * to / rate)
    return np.interp(np.arange(n) * rate / to, np.arange(len(x)), x)


def ncc(capture, ref):
    """Normalized cross-correlation of ref against every offset of capture, and the dot products."""
    n = len(capture) + len(ref)
    size = 1 << (n - 1).bit_length()
    dot = np.fft.irfft(np.fft.rfft(capture, size) * np.conj(np.fft.rfft(ref, size)), size)
    dot = dot[: len(capture) - len(ref) + 1]
    energy = np.concatenate(([0], np.cumsum(capture**2)))
    local = energy[len(ref) :] - energy[: len(capture) - len(ref) + 1]
    norm = np.sqrt(np.maximum(local, 1e-12)) * np.linalg.norm(ref)
    return dot / norm, dot


def main(argv):
    minimum = 0.5
    if "--min" in argv:
        i = argv.index("--min")
        minimum = float(argv[i + 1])
        del argv[i : i + 2]
    if len(argv) < 2:
        sys.exit(__doc__)
    capture, rate = load(argv[0])
    quarter = rate // 4
    found = []
    for path in argv[1:]:
        try:
            ref, ref_rate = load(path)
        except wave.Error as e:  # XP's start.wav is MS ADPCM
            print(f"skipped {path}: {e}", file=sys.stderr)
            continue
        ref = resample(ref, ref_rate, rate)
        starts, gains, total = [], [], 0
        for at in range(0, max(1, len(ref) - quarter // 2), quarter):
            piece = ref[at : at + quarter]
            # Near-silent quarters match anything.
            if len(piece) > len(capture) or np.sqrt(np.mean(piece**2)) < 1e-3:
                continue
            total += 1
            score, dot = ncc(capture, piece)
            k = int(np.argmax(score))
            if score[k] >= 0.9:
                starts.append(k - at)
                gains.append(20 * np.log10(max(dot[k], 1e-12) / np.dot(piece, piece)))
        if total and len(starts) >= minimum * total:
            name = os.path.splitext(os.path.basename(path))[0]
            found.append(
                (np.median(starts) / rate, name, f"{len(starts)}/{total}", np.median(gains))
            )
    for t, name, s, g in sorted(found):
        print(f"{t:8.3f}s  {name}  found {s}  gain {g:+.1f} dB")
    if not found:
        print("no match")


if __name__ == "__main__":
    main(sys.argv[1:])
