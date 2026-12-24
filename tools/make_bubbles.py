"""Makes the speech bubbles of the tutorial from the three drawn by hand, one SVG for each size.

A drawing that is only scaled gets a thinner or a thicker line. Here the shape is scaled and the line is drawn again on it:
the same width in every bubble, as wide as the thick lines of the characters, with the pressure of the pen kept.

  python3 tools/make_bubbles.py FOLDER_OF_THE_DRAWINGS      (needs numpy, pillow, scikit-image, potracer)
"""
import pathlib, re, sys
import numpy as np
import potrace
from PIL import Image, ImageDraw
from scipy.ndimage import binary_fill_holes, gaussian_filter
from skimage.morphology import medial_axis

OUT = pathlib.Path(__file__).parent.parent / 'src/tutorial'
LINE, INK = 3.0, '#E46262'   # px as shown at size 1
FINE = 10                    # pixels traced for each px
# drawing, width, height, and how square (2 is as drawn, more fills the corners); the names and sizes are also in src/js/tutorial.js
BUBBLES = {
    'bubble_connect_0': ('17_bubble_left', 272, 137, 2), 'bubble_connect_1': ('18_bubble_right', 256, 128, 2),
    'bubble_permission_0': ('17_bubble_left', 260, 131, 2), 'bubble_permission_1': ('19_bubble_large', 292, 166, 2.12),
    'bubble_profile_0': ('18_bubble_right', 228, 114, 2), 'bubble_color_0': ('17_bubble_left', 272, 137, 2),
}


def line_of(path):
    """The middle of the line and half its width there, in pixels of the drawing."""
    r, g, b, a = np.moveaxis(np.array(Image.open(path).convert('RGBA')).astype(int), 2, 0)
    ink = (a > 128) & (g < 160) & (r > 150)
    middle, half = medial_axis(np.pad(ink, 2), return_distance=True)
    y, x = np.nonzero(middle)
    return x, y, half[y, x]


def path_of(mask):
    n = lambda p: f'{p.x / FINE:.2f} {p.y / FINE:.2f}'
    # The steps between the dots the line is made of are smoothed away. The tracer follows what is False.
    smooth = gaussian_filter(mask.astype(float), FINE * .45) > .5
    out = []
    for curve in potrace.Bitmap(~smooth).trace(turdsize=400, alphamax=1.2, opttolerance=1.2):
        out.append(f'M{n(curve.start_point)}')
        out += [f'L{n(s.c)}L{n(s.end_point)}' if s.is_corner else f'C{n(s.c1)} {n(s.c2)} {n(s.end_point)}' for s in curve.segments]
        out.append('Z')
    return ''.join(out)


def squared(x, y, n):
    """The same line on a rounder rectangle. How egg-shaped the drawing is goes down; the tail and the small bends stay."""
    if n == 2:
        return (x - x.min()) / np.ptp(x), (y - y.min()) / np.ptp(y)
    u = (x - (x.min() + x.max()) / 2) / (np.ptp(x) / 2)
    v = (y - (y.min() + y.max()) / 2) / (np.ptp(y) / 2)
    r, angle = np.hypot(u, v), np.arctan2(v, u)
    near = lambda a, wide: np.abs((angle - a + np.pi) % (2 * np.pi) - np.pi) < wide
    middle = np.array([np.median(r[near(a, .5)]) for a in angle])
    middle = np.array([np.mean(middle[near(a, .3)]) for a in angle])
    out = (np.abs(np.cos(angle)) ** n + np.abs(np.sin(angle)) ** n) ** (-1 / n)
    r = out * (1 + .2 * (middle - 1)) + (r - middle)
    x, y = r * np.cos(angle), r * np.sin(angle)
    return (x - x.min()) / np.ptp(x), (y - y.min()) / np.ptp(y)


def shown_at(name):
    """How large it is shown, from what was set with tools/tutorial-adjust."""
    _, step, i = name.split('_')
    at = re.search(rf"'{step}\.{i}\.bubble': \[-?\d+, -?\d+, -?\d+, (\d+)\]", (OUT.parent / 'js/tutorial-layout.js').read_text())
    return int(at[1]) / 100 if at else 1


def make(name, drawing, w, h, square, source):
    line = LINE / shown_at(name)
    x, y, half = line_of(source / f'{drawing}.png')
    x, y = squared(x, y, square)
    half = half * (line / 2) / np.median(half)
    edge = line / 2 + .5
    px, py = edge + x * (w - 2 * edge), edge + y * (h - 2 * edge)

    def drawn(wide):
        im = Image.new('1', (w * FINE, h * FINE))
        d = ImageDraw.Draw(im)
        for cx, cy, r in zip(px * FINE, py * FINE, wide * FINE):
            d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=1)
        return np.array(im)

    # The paper ends under the line, so that no white shows around it.
    paper, ink = binary_fill_holes(drawn(half * .5)), drawn(half)
    (OUT / f'{name}.svg').write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="none">'
                                     f'<path fill="#fff" d="{path_of(paper)}"/><path fill="{INK}" fill-rule="evenodd" d="{path_of(ink)}"/></svg>\n')


if __name__ == '__main__':
    for name, (drawing, w, h, square) in BUBBLES.items():
        make(name, drawing, w, h, square, pathlib.Path(sys.argv[1]).expanduser())
        print(name, (OUT / f'{name}.svg').stat().st_size)
