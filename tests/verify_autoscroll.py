"""Portable model of the Slint edge-scroll geometry, not a UI runtime test."""
from pathlib import Path
import math

ui = (Path(__file__).resolve().parents[1] / "studio/ui/studio.slint").read_text()
assert 'edge-zone: min(44px, self.visible-height / 3)' in ui
assert 'min(18px, 3px +' in ui and 'interval: 25ms;' in ui
assert 'drag-content-y: root.visual-drag-view-y - self.content-y' in ui

def step(y, viewport, content, offset, active=True, x_inside=True):
    zone = min(44, viewport / 3)
    lower = min(0, viewport - content)
    if not active or not x_inside or not 0 <= y < viewport:
        velocity = 0
    elif y < zone and offset < 0:
        velocity = min(18, 3 + (zone - y) / 3)
    elif y > viewport - zone and offset > lower:
        velocity = -min(18, 3 + (y - (viewport - zone)) / 3)
    else:
        velocity = 0
    return min(0, max(lower, offset + velocity)), velocity

def row(y, offset, count, viewport, active=True):
    if not active or not 0 <= y < viewport or y-offset < 0:
        return -2
    return -1 if y-offset >= count*49 else math.floor((y-offset)/49)

rows, viewport = 40, 240
height = rows*49+32
offset = 0
initial = row(235, offset, rows, viewport)
for _ in range(1000):
    before = offset
    offset, speed = step(235, viewport, height, offset)
    assert offset <= before and -18 <= speed <= 0
    if speed == 0:
        break
assert offset == viewport-height and speed == 0
assert row(235, offset, rows, viewport) == -1
assert initial == 4

for _ in range(1000):
    before = offset
    offset, speed = step(5, viewport, height, offset)
    assert offset >= before and 0 <= speed <= 18
    if speed == 0:
        break
assert offset == 0 and row(5, offset, rows, viewport) == 0

# Near top/bottom with room to move; stop in center, outside, and after release.
assert step(5, viewport, height, -500)[1] > 0
assert step(235, viewport, height, -500)[1] < 0
assert step(235, viewport, height, -500, active=False) == (-500, 0)
assert step(5, viewport, height, -500, x_inside=False) == (-500, 0)
for y in (-2, 120, 242):
    assert step(y, viewport, height, -500)[1] == 0
assert step(5, viewport, viewport, 0)[1] == 0
assert step(235, viewport, viewport, 0)[1] == 0

# Verify viewport-to-content conversion for a captured source row after
# scrolling it out of view. The source-relative pointer coordinate can be large.
source = 2
offset = -600
mouse_local = 200 - source*49 - offset
view_y = source*49 + mouse_local + offset
assert view_y == 200
assert row(view_y, offset, rows, viewport) == math.floor(800/49)
print("Stage 7D scroll geometry model passed (not a Slint runtime test).")
