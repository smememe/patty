"""Colours the line around the characters of the tutorial: `rim_color.py <file.png> ...`, written back in place.

They were drawn for a white page, where this line is a pale pink; on the orange of the tutorial it was hardly there.
Run once on each drawing exported anew. The line of the speech bubbles is INK in make_bubbles.py.
"""
import sys
from PIL import Image
import numpy as np
from scipy import ndimage

DRAWN, SHOWN, WIDTH = (235, 147, 147), (229, 107, 107), 8

for path in sys.argv[1:]:
    a = np.array(Image.open(path).convert('RGBA')).astype(float)
    inside = ndimage.distance_transform_edt(np.pad(a[..., 3] > 40, 2))[2:-2, 2:-2]
    pink = (a[..., 0] > DRAWN[0] - 14) & (np.abs(a[..., 1] - a[..., 2]) < 26)
    line = (inside > 0) & (inside <= WIDTH) & pink
    much = np.clip((255 - a[..., 1]) / (255 - DRAWN[1]), 0, 1)
    for c in range(3):
        a[..., c] = np.where(line, 255 * (1 - much) + SHOWN[c] * much, a[..., c])
    Image.fromarray(a.round().astype('uint8')).save(path, optimize=True)
    print(path, int(line.sum()))
