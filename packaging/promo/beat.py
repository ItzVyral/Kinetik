#!/usr/bin/env python3
"""Beat original de la vidéo promo de Kinetik (120 BPM, la mineur, 12 mesures = 24 s).

Synthèse pure Python (aucune dépendance) : kick, clap, charleston, basse et accords. Libre de
droits : tout est généré ici. Copyright (c) 2026 ItzVyral.

    python3 packaging/promo/beat.py sortie.wav
"""
import math
import random
import struct
import sys
import wave

SR = 44100
BPM = 120.0
BEAT = 60.0 / BPM
BARS = 12
N = int(SR * BEAT * 4 * BARS)
rng = random.Random(7)

left = [0.0] * N
right = [0.0] * N
duck = [1.0] * N  # sidechain : la basse et les accords s'effacent sous le kick
kick_bus = [0.0] * N


def add(start_s, samples, gain=1.0, pan=0.0):
    i0 = int(start_s * SR)
    gl, gr = gain * (1 - max(pan, 0)), gain * (1 + min(pan, 0))
    for k, v in enumerate(samples):
        i = i0 + k
        if 0 <= i < N:
            left[i] += v * gl
            right[i] += v * gr


def kick():
    out, ph = [], 0.0
    for k in range(int(0.45 * SR)):
        t = k / SR
        f = 48 + 120 * math.exp(-t * 30)
        ph += 2 * math.pi * f / SR
        out.append(math.sin(ph) * math.exp(-t * 6.5) + (0.3 * math.exp(-t * 400) if k < 200 else 0))
    return out


def noise_burst(length, decay, hp=0.92):
    out, prev_in, prev = [], 0.0, 0.0
    for k in range(int(length * SR)):
        x = rng.uniform(-1, 1)
        y = hp * (prev + x - prev_in)  # passe-haut à un pôle
        prev_in, prev = x, y
        out.append(y * math.exp(-k / SR * decay))
    return out


def clap():
    n = noise_burst(0.28, 18, 0.85)
    tone = [math.sin(2 * math.pi * 185 * k / SR) * math.exp(-k / SR * 35) * 0.4 for k in range(len(n))]
    # trois petits claquements rapprochés, comme une vraie claque
    out = [0.0] * len(n)
    for off in (0, int(0.012 * SR), int(0.024 * SR)):
        for k in range(len(n) - off):
            out[k + off] += n[k] * 0.45
    return [a + b for a, b in zip(out, tone)]


def saw(freq, length, cutoff, attack=0.004, decay=6.0, detune=0.0):
    out, ph1, ph2, lp = [], rng.random(), rng.random(), 0.0
    a = 1 - math.exp(-2 * math.pi * cutoff / SR)
    for k in range(int(length * SR)):
        t = k / SR
        ph1 = (ph1 + freq / SR) % 1.0
        ph2 = (ph2 + freq * (1 + detune) / SR) % 1.0
        x = (2 * ph1 - 1) + (2 * ph2 - 1 if detune else 0)
        lp += a * (x - lp)
        env = min(1.0, t / attack) * math.exp(-t * decay)
        out.append(lp * env)
    return out


def note(name):
    names = {'C': -9, 'D': -7, 'E': -5, 'F': -4, 'G': -2, 'A': 0, 'B': 2}
    semis = names[name[0]] + (int(name[1:]) - 4) * 12
    return 440.0 * 2 ** (semis / 12)


PROG = [('A2', ['A3', 'C4', 'E4']), ('F2', ['F3', 'A3', 'C4']),
        ('C3', ['G3', 'C4', 'E4']), ('G2', ['G3', 'B3', 'D4'])]

K = kick()
for bar in range(BARS):
    t0 = bar * 4 * BEAT
    full = 2 <= bar < 10
    bass_note, chord = PROG[bar % 4]
    for b in range(4):
        t = t0 + b * BEAT
        if full or b == 0 or bar >= 10:
            i0 = int(t * SR)
            for k, v in enumerate(K):
                if i0 + k < N:
                    kick_bus[i0 + k] += v * 0.95
            i0 = int(t * SR)
            for k in range(int(0.22 * SR)):
                if i0 + k < N:
                    duck[i0 + k] = min(duck[i0 + k], 0.35 + 0.65 * (k / (0.22 * SR)) ** 1.5)
        if full and b in (1, 3):
            add(t, clap(), 0.55)
        # charleston : croches, ouverte sur le contretemps
        if bar >= 1:
            add(t, noise_burst(0.05, 90), 0.16, pan=0.3)
            add(t + BEAT / 2, noise_burst(0.18, 16) if full else noise_burst(0.05, 90), 0.13, pan=-0.3)
        # basse en croches (sauf l'intro)
        if bar >= 2:
            for e in range(2):
                f = note(bass_note) * (2 if (b == 3 and e == 1) else 1)
                add(t + e * BEAT / 2, saw(f, BEAT / 2 * 0.95, 420, decay=5), 0.42)
        # accords en contretemps
        if bar >= 1:
            stab = [0.0] * int(0.3 * SR)
            for n_ in chord:
                for k, v in enumerate(saw(note(n_), 0.3, 1800 if full else 900, attack=0.006, decay=9, detune=0.006)):
                    stab[k] += v / 3
            add(t + BEAT / 2, stab, 0.32 if full else 0.22, pan=0.15 if b % 2 else -0.15)

# sidechain sur tout sauf le kick, puis le kick par-dessus
peak = 1e-9
for i in range(N):
    l, r = left[i] * duck[i] + kick_bus[i], right[i] * duck[i] + kick_bus[i]
    left[i], right[i] = math.tanh(l * 1.2), math.tanh(r * 1.2)
    peak = max(peak, abs(left[i]), abs(right[i]))

# fondu de sortie sur la dernière mesure
fade0 = int(SR * BEAT * 4 * (BARS - 1))
with wave.open(sys.argv[1] if len(sys.argv) > 1 else 'beat.wav', 'wb') as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    frames = bytearray()
    for i in range(N):
        g = 0.89 / peak * (1 - max(0, i - fade0) / (N - fade0))
        frames += struct.pack('<hh', int(left[i] * g * 32767), int(right[i] * g * 32767))
    w.writeframes(bytes(frames))
