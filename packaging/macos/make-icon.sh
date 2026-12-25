#!/usr/bin/env bash
# Generate a macOS AppIcon.icns using only stock macOS tools (python3, sips, iconutil).
set -euo pipefail

if [ "$#" -ne 1 ]; then
	echo "Usage: $0 <output.icns>" >&2
	exit 1
fi

OUT_ICNS="$1"
OUT_DIR="$(dirname "$OUT_ICNS")"
mkdir -p "$OUT_DIR"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

BASE_PNG="$TMP_DIR/icon-1024.png"
ICONSET_DIR="$TMP_DIR/AppIcon.iconset"
mkdir -p "$ICONSET_DIR"

# Render a crisp anti-aliased 1024x1024 icon via pure Python stdlib (analytical SDF).
/usr/bin/python3 - "$BASE_PNG" <<'PYEOF'
import math
import struct
import sys
import zlib

SIZE = 1024
OUT = sys.argv[1]


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else (hi if v > hi else v)


def smooth(edge_dist, aa=1.5):
    return clamp(0.5 - edge_dist / aa)


def sd_rounded_box(px, py, cx, cy, hx, hy, r):
    dx = abs(px - cx) - hx + r
    dy = abs(py - cy) - hy + r
    out = math.hypot(max(dx, 0.0), max(dy, 0.0))
    inside = min(max(dx, dy), 0.0)
    return out + inside - r


def sd_segment(px, py, ax, ay, bx, by):
    vx = bx - ax
    vy = by - ay
    wx = px - ax
    wy = py - ay
    denom = vx * vx + vy * vy
    t = clamp((wx * vx + wy * vy) / denom) if denom > 0.0 else 0.0
    dx = wx - vx * t
    dy = wy - vy * t
    return math.hypot(dx, dy)


def blend(dst_r, dst_g, dst_b, dst_a, sr, sg, sb, sa):
    if sa <= 0.0:
        return dst_r, dst_g, dst_b, dst_a
    out_a = sa + dst_a * (1.0 - sa)
    if out_a <= 1e-6:
        return 0.0, 0.0, 0.0, 0.0
    inv = 1.0 / out_a
    r = (sr * sa + dst_r * dst_a * (1.0 - sa)) * inv
    g = (sg * sa + dst_g * dst_a * (1.0 - sa)) * inv
    b = (sb * sa + dst_b * dst_a * (1.0 - sa)) * inv
    return r, g, b, out_a


def write_png(path, width, height, rows):
    def chunk(tag, data):
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(raw, 6))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


grid_xs = (256.0, 412.0, 568.0, 724.0)
grid_ys = (268.0, 424.0, 580.0, 736.0)

# Match packaging/macos/icon.svg geometry.
rows = []
for y in range(SIZE):
    py = y + 0.5
    t_bg = clamp((py - 100.0) / 824.0)
    bg_r = 30.0 + (13.0 - 30.0) * t_bg
    bg_g = 34.0 + (16.0 - 34.0) * t_bg
    bg_b = 40.0 + (20.0 - 40.0) * t_bg

    rim_r = 76.0 + (34.0 - 76.0) * t_bg
    rim_g = 84.0 + (38.0 - 84.0) * t_bg
    rim_b = 96.0 + (44.0 - 96.0) * t_bg

    near_grid_y = min(abs(py - gy) for gy in grid_ys)
    row = bytearray(SIZE * 4)
    offset = 0

    for x in range(SIZE):
        px = x + 0.5
        r = g = b = a = 0.0

        # Subtle soft drop shadow below icon body.
        d_shadow = sd_rounded_box(px, py - 10.0, 512.0, 512.0, 412.0, 412.0, 185.0)
        if d_shadow < 22.0:
            sh = clamp(1.0 - max(d_shadow, 0.0) / 22.0)
            r, g, b, a = blend(r, g, b, a, 0.0, 0.0, 0.0, 0.28 * sh * sh)

        # Icon squircle body.
        d_box = sd_rounded_box(px, py, 512.0, 512.0, 412.0, 412.0, 185.0)
        body_cov = smooth(d_box, 1.5)
        if body_cov > 0.0:
            ir, ig, ib = bg_r, bg_g, bg_b
            ia = 1.0

            # Diagram grid inside body.
            near_grid_x = min(abs(px - gx) for gx in grid_xs)
            if near_grid_x < 1.8 or near_grid_y < 1.8:
                ga = max(smooth(near_grid_x - 1.0, 1.2), smooth(near_grid_y - 1.0, 1.2))
                ir, ig, ib, ia = blend(ir, ig, ib, ia, 255.0, 255.0, 255.0, 0.06 * ga)

            # Upper neutral main line.
            d_top = sd_segment(px, py, 140.0, 424.0, 884.0, 424.0) - 17.0
            if d_top < 2.0:
                ir, ig, ib, ia = blend(ir, ig, ib, ia, 100.0, 116.0, 139.0, smooth(d_top, 1.5))

            # Lower main line (approach + straight).
            d_bot = sd_segment(px, py, 140.0, 628.0, 884.0, 628.0) - 17.0
            if d_bot < 2.0:
                ir, ig, ib, ia = blend(ir, ig, ib, ia, 229.0, 231.0, 235.0, smooth(d_bot, 1.5))

            # Active cleared route: crossover up-right then exit right.
            d_cross = min(
                sd_segment(px, py, 364.0, 628.0, 568.0, 424.0),
                sd_segment(px, py, 568.0, 424.0, 884.0, 424.0),
            ) - 17.0
            if d_cross < 14.0:
                # Soft emerald glow along cleared route.
                if d_cross > -2.0:
                    glow = clamp(1.0 - max(d_cross, 0.0) / 14.0)
                    ir, ig, ib, ia = blend(ir, ig, ib, ia, 34.0, 197.0, 94.0, 0.22 * glow * glow)
                if d_cross < 2.0:
                    ir, ig, ib, ia = blend(ir, ig, ib, ia, 34.0, 197.0, 94.0, smooth(d_cross, 1.5))

            # Train berth bar on lower left approach.
            d_berth = sd_rounded_box(px, py, 264.0, 628.0, 68.0, 27.0, 14.0)
            if d_berth < 2.0:
                ir, ig, ib, ia = blend(ir, ig, ib, ia, 250.0, 250.0, 250.0, smooth(d_berth, 1.5))

            # Rim border stroke inside the squircle edge.
            d_rim = abs(d_box + 5.0) - 5.0
            if d_rim < 2.0:
                ir, ig, ib, ia = blend(ir, ig, ib, ia, rim_r, rim_g, rim_b, smooth(d_rim, 1.5))

            r, g, b, a = blend(r, g, b, a, ir, ig, ib, ia * body_cov)

        # Signal aspect glows (subtle outside/over housing).
        dg = math.hypot(px - 322.0, py - 264.0)
        if dg < 82.0:
            t = clamp(1.0 - dg / 82.0)
            r, g, b, a = blend(r, g, b, a, 34.0, 197.0, 94.0, 0.42 * t * t)

        dr = math.hypot(px - 702.0, py - 734.0)
        if dr < 68.0:
            t = clamp(1.0 - dr / 68.0)
            r, g, b, a = blend(r, g, b, a, 239.0, 68.0, 68.0, 0.36 * t * t)

        # Proceed (upper left) signal housing.
        d_sig1 = sd_rounded_box(px, py, 322.0, 292.0, 44.0, 74.0, 44.0)
        if d_sig1 < 2.0:
            r, g, b, a = blend(r, g, b, a, 9.0, 11.0, 14.0, smooth(d_sig1, 1.5))
            d_s1_rim = abs(d_sig1 + 3.0) - 3.0
            if d_s1_rim < 2.0:
                r, g, b, a = blend(r, g, b, a, 156.0, 163.0, 175.0, smooth(d_s1_rim, 1.5))
        d_green = math.hypot(px - 322.0, py - 264.0) - 22.0
        if d_green < 2.0:
            r, g, b, a = blend(r, g, b, a, 34.0, 197.0, 94.0, smooth(d_green, 1.5))
        d_off1 = math.hypot(px - 322.0, py - 322.0) - 18.0
        if d_off1 < 2.0:
            r, g, b, a = blend(r, g, b, a, 31.0, 41.0, 55.0, smooth(d_off1, 1.5))

        # Stop (lower right) signal housing.
        d_sig2 = sd_rounded_box(px, py, 702.0, 758.0, 38.0, 64.0, 38.0)
        if d_sig2 < 2.0:
            r, g, b, a = blend(r, g, b, a, 9.0, 11.0, 14.0, smooth(d_sig2, 1.5))
            d_s2_rim = abs(d_sig2 + 3.0) - 3.0
            if d_s2_rim < 2.0:
                r, g, b, a = blend(r, g, b, a, 156.0, 163.0, 175.0, smooth(d_s2_rim, 1.5))
        d_red = math.hypot(px - 702.0, py - 734.0) - 18.0
        if d_red < 2.0:
            r, g, b, a = blend(r, g, b, a, 239.0, 68.0, 68.0, smooth(d_red, 1.5))
        d_off2 = math.hypot(px - 702.0, py - 784.0) - 14.0
        if d_off2 < 2.0:
            r, g, b, a = blend(r, g, b, a, 31.0, 41.0, 55.0, smooth(d_off2, 1.5))

        row[offset] = int(clamp(r, 0.0, 255.0) + 0.5)
        row[offset + 1] = int(clamp(g, 0.0, 255.0) + 0.5)
        row[offset + 2] = int(clamp(b, 0.0, 255.0) + 0.5)
        row[offset + 3] = int(clamp(a * 255.0, 0.0, 255.0) + 0.5)
        offset += 4
    rows.append(bytes(row))

write_png(OUT, SIZE, SIZE, rows)
PYEOF

for spec in \
	"16:icon_16x16.png" \
	"32:icon_16x16@2x.png" \
	"32:icon_32x32.png" \
	"64:icon_32x32@2x.png" \
	"128:icon_128x128.png" \
	"256:icon_128x128@2x.png" \
	"256:icon_256x256.png" \
	"512:icon_256x256@2x.png" \
	"512:icon_512x512.png" \
	"1024:icon_512x512@2x.png"; do
	px="${spec%%:*}"
	name="${spec#*:}"
	/usr/bin/sips -z "$px" "$px" "$BASE_PNG" --out "$ICONSET_DIR/$name" >/dev/null
done

/usr/bin/iconutil -c icns "$ICONSET_DIR" -o "$OUT_ICNS"
echo "Generated icon: $OUT_ICNS"
