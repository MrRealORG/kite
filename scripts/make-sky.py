"""Paints Kite's sky assets once (soft clouds and the moon) as small WebP files.
Run: python3 scripts/make-sky.py   (needs numpy, scipy, pillow)
The app only moves these pictures (transform/opacity), so the sky costs almost nothing at run time."""
import numpy as np
from scipy.ndimage import gaussian_filter, zoom
from PIL import Image
import os

OUT = os.path.join(os.path.dirname(__file__), '..', 'public', 'sky')
rng = np.random.default_rng(7)

def fbm(h, w, octaves=6, base=4, seed=0):
    r = np.random.default_rng(seed)
    out = np.zeros((h, w)); amp = 1.0; tot = 0
    for o in range(octaves):
        f = base * 2 ** o
        g = r.random((max(2, int(h / w * f) + 2), f + 2))
        up = zoom(g, (h / (g.shape[0] - 1), w / (g.shape[1] - 1)), order=3)[:h, :w]
        out += amp * up; tot += amp; amp *= 0.5
    return out / tot

def cloud(w, h, puffs, seed, soft=1.0, flat_base=None, wrap=False):
    """Cumulus: a height field made of many lit spheres (puffs, in 0..1 of width/height),
    eroded at the edge with noise, lit from the top left, grey-blue underneath."""
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    hf = np.zeros((h, w))
    for cx, cy, r in puffs:
        rr = r * w
        dx = np.abs(xx - cx * w)
        if wrap:
            dx = np.minimum(dx, w - dx)
        d2 = dx ** 2 + (yy - cy * h) ** 2
        sph = np.sqrt(np.clip(rr * rr - d2, 0, None))
        hf = np.maximum(hf, sph)  # union of spheres
    n = fbm(h, w, 6, 6, seed)
    n2 = fbm(h, w, 6, 24, seed + 1)
    edge = hf / (hf.max() + 1e-6)
    inside = hf > 0
    hf = np.where(inside, hf * (0.75 + 0.5 * n) + w * 0.01 * (n2 - 0.5), 0)
    if flat_base is not None:
        hf *= np.clip((flat_base * h - yy) / (h * 0.06) + 1, 0, 1) ** 0.5
    hf = np.clip(hf, 0, None)
    hf = gaussian_filter(hf, 2.5, mode=(['nearest', 'wrap'] if wrap else 'constant'))
    alpha = np.clip(hf / (w * 0.045 * soft), 0, 1)
    alpha = alpha * alpha * (3 - 2 * alpha)
    # wispy, uneven edge
    alpha *= np.clip(0.55 + 0.9 * fbm(h, w, 5, 18, seed + 2) + alpha, 0, 1)
    alpha = gaussian_filter(alpha, 1.6, mode=(['nearest', 'wrap'] if wrap else 'constant'))
    gy, gx = np.gradient(gaussian_filter(hf, 7, mode=(['nearest', 'wrap'] if wrap else 'constant')))
    nz = np.ones_like(hf) * 2.0
    norm = np.sqrt(gx ** 2 + gy ** 2 + nz ** 2)
    nx, ny, nzz = -gx / norm, -gy / norm, nz / norm
    L = np.array([-0.35, -0.75, 0.56]); L /= np.linalg.norm(L)
    lam = np.clip(nx * L[0] + ny * L[1] + nzz * L[2], 0, 1)
    depth = np.clip(yy / h, 0, 1)
    light = 0.5 + 0.6 * lam - 0.2 * depth ** 1.5 + 0.05 * (n2 - 0.5)
    # thin edges let light through (silver lining)
    light += 0.18 * (1 - alpha) ** 2
    light = np.clip(light, 0, 1)
    lit = np.array([255, 255, 255.0]); dark = np.array([158, 178, 204.0])
    rgb = dark[None, None] + (lit - dark)[None, None] * light[..., None]
    img = np.dstack([np.clip(rgb, 0, 255), alpha * 255]).astype(np.uint8)
    return Image.fromarray(img, 'RGBA')

def save(img, name, q=80):
    img.save(os.path.join(OUT, name), 'WEBP', quality=q, method=6)
    print(name, os.path.getsize(os.path.join(OUT, name)), 'bytes')

os.makedirs(OUT, exist_ok=True)

# A long bank of cloud along the bottom, wide enough to scroll and tile seamlessly.
W, H = 2400, 520
puffs = []
x = 0.0
while x < 1.0:
    r = rng.uniform(0.03, 0.07)
    puffs.append((x, 0.5 + rng.uniform(-0.1, 0.1), r))
    puffs.append((x + rng.uniform(-0.02, 0.02), 0.6 + rng.uniform(-0.05, 0.05), r * rng.uniform(0.5, 0.8)))
    x += r * 0.8
for j in range(60):
    puffs.append((j / 60, rng.uniform(0.85, 1.1), rng.uniform(0.06, 0.09)))
    puffs.append((j / 60 + 0.008, rng.uniform(0.7, 0.85), rng.uniform(0.05, 0.08)))
bank = cloud(W, H, puffs, 11, soft=1.4, wrap=True)
fill = np.array(bank)
save(Image.fromarray(fill, 'RGBA').resize((1600, 347), Image.LANCZOS), 'bank.webp', 78)

# Single drifting clouds.
for i, (w, h, n) in enumerate([(900, 360, 7), (700, 280, 5), (520, 210, 4)]):
    p = []
    for j in range(n * 3):
        u = j / (n * 3 - 1)
        cx = 0.16 + 0.68 * u + rng.uniform(-0.02, 0.02)
        hump = np.sin(np.pi * u) ** 0.9
        rad = (0.035 + 0.075 * hump) * rng.uniform(0.85, 1.15)
        p.append((cx, 0.7 - 0.3 * hump + rng.uniform(-0.04, 0.04), rad))
        p.append((cx, 0.72, 0.05 + 0.03 * hump))
    c = cloud(w, h, p, 20 + i, soft=1.3, flat_base=0.84)
    save(c.resize((w * 2 // 3, h * 2 // 3), Image.LANCZOS), f'cloud{i + 1}.webp', 76)

# The moon: soft maria, small craters, a limb that darkens toward the edge.
S = 320
yy, xx = np.mgrid[0:S, 0:S].astype(float)
cx = cy = S / 2; R = S * 0.46
r = np.sqrt((xx - cx) ** 2 + (yy - cy) ** 2) / R
disk = np.clip((1 - r) * R / 1.5, 0, 1)
z = np.sqrt(np.clip(1 - r ** 2, 0, 1))
tone = 0.82 + 0.18 * fbm(S, S, 6, 4, 3)
maria = gaussian_filter(np.clip((fbm(S, S, 5, 3, 5) - 0.5) * 6, 0, 1), 6)
tone -= 0.22 * maria
for _ in range(22):
    px, py = rng.uniform(0.15, 0.85, 2) * S; pr = rng.uniform(2, 13)
    dd = np.sqrt((xx - px) ** 2 + (yy - py) ** 2) / pr
    tone -= 0.05 * np.exp(-(dd ** 2) * 1.5)
    tone += 0.025 * np.exp(-((dd - 1.0) ** 2) * 10)
light = 0.55 + 0.45 * z
lum = np.clip(tone * light, 0, 1)
col = np.dstack([245 * lum, 241 * lum, 228 * lum])
moon = np.dstack([col, disk * 255]).astype(np.uint8)
save(Image.fromarray(moon, 'RGBA').resize((200, 200), Image.LANCZOS), 'moon.webp', 82)
