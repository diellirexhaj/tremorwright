<h1 align="center">Tremorwright</h1>

<p align="center">Film a running machine with your phone. See it shake. Get the likely cause, with the reasons.<br>One Windows program, everything stays on your computer.</p>

<p align="center"><img src="media/1-window.png" width="900" alt="The window of Tremorwright. In the middle a film of a blue motor, left as filmed, right with the movement enlarged. Below it frequencies, waterfall, path and movement. On the right the 3D model with a glowing foot and the report: looseness."></p>

A motor that runs looks as if it stood still. In truth it moves by a few hundredths of a millimetre, and how it moves tells what is wrong with it. Tremorwright measures that movement in an ordinary film, draws it many times larger, and says what it looks like: out of balance, shafts not in line, something loose, a damaged bearing, or resonance.

## Film

<a href="https://github.com/diellirexhaj/tremorwright/blob/main/media/3-machine.mp4"><img src="media/film.jpg" width="720" alt="An old blue motor with a gearbox in a pump room, marked as an AI-generated clip, with a play button"></a>

Click the picture to play it. The first three seconds are an AI-generated clip, made from a picture of this model, and it says so. Everything after that is the 3D model in the program. The clip was never measured.

## How to use it

1. Download `tremorwright-windows-x64.zip` from the [releases](https://github.com/diellirexhaj/tremorwright/releases), unpack it and start `tremorwright.exe`. The file is not signed, so Windows may show "Windows protected your PC": choose *More info*, then *Run anyway*. An example is open already: a simulated pump with a loose foot.
2. Click **Open a film** and choose a film of your own machine. Put the phone on something solid that does not shake, use good light, and stay close enough that the machine fills the picture.
3. Type in the speed from the name plate, and say which spot sits on which part.
4. Read the report. Drag the orange line to compare the film with the enlarged movement.

Best film: 60 pictures each second or more, ten seconds at full speed, then **switch the machine off and keep filming**. While it slows down, resonance shows itself.

**Virtual machine** breaks a simulated machine on purpose, films it, and lets you compare the answer with the truth.

## What a film can and cannot show

A camera with 60 pictures each second shows beats up to 30 Hz as they are. A faster beat does not vanish, it appears at a wrong, slower place, like the wheels of a coach in an old western. Tremorwright knows the speed of the machine, so it calculates where each beat must appear and says so in the chart. When two beats fall on the same place, no program can tell them apart. Then the report says that this film hides them.

| Pictures each second | Up to here as it is | Motor at 1480 turns a minute (24.7 Hz) |
|---|---|---|
| 30 | 15 Hz | Even the first beat is folded. Works only with a known speed. |
| 60 | 30 Hz | First beat as it is, the others folded. |
| 120 | 60 Hz | First two beats as they are. |
| 240 | 120 Hz | First four as they are. |

Phones do not read a picture at once but line by line. Tremorwright takes that into account when it knows how long the reading takes, which it finds out from the flicker of lamps on the mains.

## How well does it work?

All numbers here come from **simulated** machines. No real machine has been tested yet.

**2400 machines it had never seen**, judged from their movement, made as rough as a compressed phone film would give it:

![Results of the blind test for each fault](media/6-blind-test.png)

- It names a cause in 69 % of the cases. When it does, it is right **79 %** of the time.
- The chance it shows is honest: when it says about 70 %, it is right in 72 % of the cases, at about 92 % in 94 %.
- With 30 pictures each second it finds the right answer in 52 % of all cases, with 60 or more in 70 %.
- Of 400 damaged bearings only 49 move the housing enough for a camera. The other 351 count as "runs well" here.

**28 complete films it had never seen**, drawn, compressed, and then opened like any other film:

| | Films | Right | Not decided | Wrong |
|---|---|---|---|---|
| Something is wrong that a camera can see | 19 | 4 | 13 | 2 |
| Runs well, or a bearing that a camera cannot see | 9 | 7 | 2 | 0 |
| All | 28 | 11 | 15 | 2 |

So with whole films it is careful: it seldom names the wrong thing, but with a real fault it often says that it cannot decide. 28 films are few, the numbers can easily be off by 15 points or more.

Two reasons for the gap. Compression makes very small movement 10 to 15 % too small. And a close-up **held in the hand** hides the movement of the machine in that of the hand, so put the phone down.

## What is not proven

- **Real machines.** The physics is simplified: stiff bodies on springs, bearings with play, a coupling that bends. A real pump has more ways to shake. Until somebody compares it with a sensor, treat the answer as a hint.
- **One kind of machine.** It learned from one layout: motor, coupling, gearbox, pump. A fan with a belt is something else.
- **Bearings.** Early damage moves the housing far less than a camera can see. If the report does not mention a bearing, that says nothing about the bearing.
- **A loose foot behind the machine** is not in the film. Film both sides.
- It is not a safety check and does not replace a measurement by a professional.

## How it works

1. **Movement.** The angles of small wave patterns (Gabor filters) in the picture change when something moves, long before a whole pixel is reached. From two sizes of pattern the program calculates the movement of every 8 x 8 cell.
2. **The hand.** What the still background does is the camera. Only its slow part is taken out, so that no vibration gets lost with it.
3. **Enlarging.** Each picture of the film is bent by the measured movement, many times larger. Nothing is painted in.
4. **Signs.** Eleven numbers with a meaning, such as "twice per turn against once per turn" or "one foot moves against the base".
5. **Answer.** A small model with readable weights ([weights.txt](crates/doctor/src/weights.txt)) turns the signs into chances. Every reason in the report is one of these signs with its share. Below 50 % it says that it is not decided.

The 3D machine has 1476 parts, all made in code. Its vibration comes from the same physics that made the training data.

## Others who do this

The leading paid product is **Iris M by RDI Technologies**, with its own cameras, measured in industry for years, and trained people behind it. Tremorwright does not replace it. **ViMag** (free, MIT) enlarges films and shows frequency response. Several other free programs enlarge motion. What I did not find in the ones I looked at is a named cause with written reasons together with a published test on machines the program had not seen. I may have missed one.

**Patents.** RDI and MIT hold US patents on parts of this field, among them phase-based enlarging (US 9324005), measuring in a chosen area of a film (US 9704266), and ways to show it (US 10459615, US 11423551, US 11600303). Tremorwright does not colour moving parts and does not build its film from one reference picture, but that is a choice of design and not legal advice. Whoever wants to sell it or offer it in the USA should have it checked first.

## Build it

With [Rust](https://rustup.rs) 1.95 or newer, on Windows 10 or 11 with a graphics card that knows Vulkan or DirectX 12:

```
cargo run --release -p tremorwright-app
```

Repeat the tests:

```
cargo test --release
cargo run --release -p tremorwright-studio --example school -- train 500
cargo run --release -p tremorwright-studio --example school -- blind 400
cargo run --release -p tremorwright-studio --example films -- 9500000 28
```

MIT licence. Other people's work inside: [THIRD-PARTY.md](THIRD-PARTY.md).
