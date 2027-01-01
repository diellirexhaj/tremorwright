"""Picture 6: what came out of the blind test, drawn in the look of the program. The numbers are from `school blind 400`."""
from PIL import Image, ImageDraw, ImageFont

ROWS = [  # truth, right, undecided, wrong
    ("Runs well", 574, 122, 55), ("Resonance", 211, 120, 69), ("Shafts not in line", 193, 136, 71),
    ("Something is loose", 168, 166, 66), ("Out of balance", 129, 194, 77), ("Damaged bearing *", 26, 15, 8)]
DESK, HEAD, TEXT, SOFT, LAMP, UP, BAD = (12, 15, 16), (27, 33, 34), (232, 236, 236), (140, 150, 150), (255, 122, 26), (164, 222, 90), (222, 74, 58)
font = lambda s: ImageFont.truetype("C:/Windows/Fonts/bahnschrift.ttf", s)
W, H = 1600, 900
im = Image.new("RGB", (W, H), DESK)
d = ImageDraw.Draw(im)
d.text((70, 50), "2400 machines, and it had never seen one of them", font=font(44), fill=TEXT)
d.text((70, 112), "The program only gets the movement, as rough as a phone film would give it. All machines are simulated.", font=font(24), fill=SOFT)
x0, x1 = 360, 1530
for x, c, t in [(x0, UP, "right"), (x0 + 130, (92, 102, 104), "does not decide"), (x0 + 370, BAD, "wrong")]:
    d.rectangle((x, 176, x + 20, 196), fill=c)
    d.text((x + 30, 171), t, font=font(24), fill=TEXT)
for k, (name, *v) in enumerate(ROWS):
    y = 226 + k * 84
    d.text((70, y + 12), name, font=font(28), fill=TEXT)
    d.text((70, y + 44), f"{sum(v)} machines", font=font(18), fill=SOFT)
    x = x0
    for n, c, ink in zip(v, (UP, (72, 82, 84), BAD), (DESK, TEXT, TEXT)):
        w = (x1 - x0) * n / sum(v)
        d.rectangle((x, y, x + w - 3, y + 62), fill=c)
        d.text((x + w / 2, y + 31), f"{100 * n / sum(v):.0f} %", font=font(26), fill=ink, anchor="mm")
        x += w
right, wrong = sum(r[1] for r in ROWS), sum(r[3] for r in ROWS)
assert sum(sum(r[1:]) for r in ROWS) == 2400
d.line((70, 745, 1530, 745), fill=HEAD, width=2)
d.text((70, 764), f"When it names something, it is right {100 * right / (right + wrong):.0f} % of the time.", font=font(32), fill=LAMP)
d.text((70, 815), "* Only 49 of 400 damaged bearings move the housing enough for a camera. The other 351 count as \"runs well\".", font=font(21), fill=SOFT)
im.save("media/6-blind-test.png")
