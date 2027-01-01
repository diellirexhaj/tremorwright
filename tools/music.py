"""Music for the four films: music.py NAME. Writes a score for wright-score, renders it and mixes work/music/NAME.wav"""
import json, os, random, subprocess, sys

FF = os.path.expandvars(r"%APPDATA%\Python\Python314\site-packages\imageio_ffmpeg\binaries\ffmpeg-win-x86_64-v7.1.exe")
OUT = "work/music"

# seconds, beats per minute, when the drums come in, when they stop, root key, chords (steps from the root), sounds
FILMS = {
    "f1": dict(long=16.2, bpm=120, drop=3.0, end=15.0, root=45, chords=[0, 0, 3, -2], lead="Rubber bands", drums="Dance floor", low="Quarter wobble", pad=None),
    "f2": dict(long=18.0, bpm=104, drop=2.3, end=16.6, root=43, chords=[0, -4, 3, -2], lead="Clockmaker", drums="Dry funk", low="Warm and loud", pad="Glowing wires"),
    "f3": dict(long=22.0, bpm=96, drop=2.5, end=20.0, root=41, chords=[0, 3, -4, -2], lead="Marble run", drums="Modern pop", low="Deep and long", pad="Glowing wires"),
    "f4": dict(long=20.0, bpm=112, drop=4.3, end=18.0, root=40, chords=[0, 1, 0, -2], lead="Ticker tape", drums="Sixteenth funk", low="Round and short", pad="Frost on the bridge"),
}


def score(name, f):
    dice = random.Random(name)
    beat = 60 / f["bpm"]
    lead, drums, low, pad = [], [], [], []

    def note(track, t, key, strong, long):
        if t < f["long"] - 0.3:
            track.append([round(t, 4), "on", key, round(min(strong, 1), 3)])
            track.append([round(min(t + long, f["long"] - 0.05), 4), "off", key])

    # The drop lies on a beat: count from it, backwards for the opening
    first = f["drop"] % beat
    n = int((f["long"] - first) / beat) + 1
    zero = round((f["drop"] - first) / beat)
    for b in range(n):
        t, k = first + b * beat, b - zero
        chord = f["chords"][(k // 4) % 4]
        on = f["drop"] - 0.01 <= t < f["end"]
        steps = [0, 7, 12, 15, 19, 12, 7, 10]
        if on or k % 2 == 0:
            for h in range(4 if on else 1):
                if on and h == 3 and dice.random() < 0.4:
                    continue
                key = f["root"] + 24 + chord + steps[(k * 4 + h) % 8]
                note(lead, t + h * beat / 4, key, (0.62 if h == 0 else 0.42) + dice.uniform(-0.05, 0.05), beat * 0.22)
        if on:
            note(drums, t, 36, 0.92 if k % 4 == 0 else 0.8, 0.1)
            if k % 2 == 1:
                note(drums, t, 38, 0.8, 0.1)
            for h in range(4):
                note(drums, t + h * beat / 4, 46 if h == 2 and k % 4 == 3 else 42, [0.55, 0.28, 0.45, 0.25][h], 0.05)
            if k % 2 == 0:
                note(low, t, f["root"] - 12 + chord, 0.85, beat * 1.3)
            elif dice.random() < 0.6:
                note(low, t + beat / 2, f["root"] - 12 + chord, 0.65, beat * 0.4)
        if k % 4 == 0:
            for s in (0, 7, 12, 15):
                note(pad, t, f["root"] + 12 + chord + s, 0.45, beat * 3.9)
    # One last stroke for the end
    for s in (0, 7, 12, 24):
        note(lead, f["end"], f["root"] + 12 + s, 0.8, 1.5)
    note(drums, f["end"], 36, 1.0, 0.1)
    note(drums, f["end"], 49, 0.7, 0.4)
    tracks = [("lead", "wavewright", f["lead"], lead), ("drums", "drumwright", f["drums"], drums), ("low", "subwright", f["low"], low)]
    if f["pad"]:
        tracks.append(("pad", "cloudwright", f["pad"], pad))
    first_step = [{"plugin": p, "preset": s, "out": f"{OUT}/{name}-{n}.wav", "events": sorted(e, key=lambda e: e[0])} for n, p, s, e in tracks]
    room = [{"plugin": "hallwright", "preset": "Steel plate", "input": f"{OUT}/{name}-lead.wav", "out": f"{OUT}/{name}-lead-room.wav"}]
    return {"seconds": f["long"], "steps": [first_step, room]}, [t[0] for t in tracks]


name = sys.argv[1]
f = FILMS[name]
if len(sys.argv) > 2:
    f["long"], f["drop"], f["end"] = map(float, sys.argv[2:5])
os.makedirs(OUT, exist_ok=True)
s, tracks = score(name, f)
json.dump(s, open(f"{OUT}/{name}.json", "w"))
subprocess.run(["wright-score", "play", f"{OUT}/{name}.json"], check=True)
loud = {"lead": 0.55, "drums": 0.8, "low": 0.6, "pad": 0.35}
files = [f"{OUT}/{name}-{'lead-room' if t == 'lead' else t}.wav" for t in tracks]
parts = "".join(f"[{i}]volume={loud[t]}[a{i}];" for i, t in enumerate(tracks)) + "".join(f"[a{i}]" for i in range(len(tracks)))
cut = f"atrim=0:{f['long']},afade=t=out:st={f['long'] - 1.2}:d=1.2"
subprocess.run([FF, "-v", "error", "-y", *sum((["-i", p] for p in files), []), "-filter_complex", f"{parts}amix=inputs={len(tracks)}:normalize=0,loudnorm=I=-15:TP=-1.5,aresample=192000,alimiter=limit=0.56:attack=3:release=80:level=false,aresample=48000,{cut}", "-ar", "48000", f"{OUT}/{name}.wav"], check=True)
