"""Decode the pixel-coded frame counter burned into the synthetic test media."""
from PIL import Image

from make_test_media import BITS, BOX, SEG_FRAMES, STEP, X0, Y0, box_x


def _luma(img, x: int, y: int) -> float:
    """Mean luma of the inner 8x8 area of a counter box (avoids compression edges)."""
    cx, cy = x + BOX // 2, y + BOX // 2
    px = [img.getpixel((cx + dx, cy + dy)) for dx in range(-4, 4) for dy in range(-4, 4)]
    return sum(px) / len(px)


def decode_frame_number(png_path) -> int:
    """Return the global frame number shown in a screenshot at source resolution."""
    img = Image.open(png_path).convert("L")
    white = _luma(img, X0, Y0)
    black = _luma(img, X0 + STEP, Y0)
    if white - black < 100:
        raise ValueError(f"reference boxes unreadable in {png_path}: white={white} black={black}")
    threshold = (white + black) / 2
    value = 0
    for bit in range(BITS):
        if _luma(img, box_x(bit), Y0) > threshold:
            value |= 1 << bit
    return value


def segment_of(frame: int) -> int:
    return frame // SEG_FRAMES


if __name__ == "__main__":
    import sys
    for path in sys.argv[1:]:
        print(path, decode_frame_number(path))
