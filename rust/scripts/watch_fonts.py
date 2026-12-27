"""Rebuild the embedded alpha masks with Pillow and Ubuntu Bold."""
import sys
from pathlib import Path

from PIL import ImageFont

source = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf"
output = Path(__file__).resolve().parents[1] / "src/graphics/fonts"


def generate(name, size, alphabet):
    font = ImageFont.truetype(source, size)
    font.set_variation_by_name("Bold")
    digit_width = round(max(font.getlength(c) for c in "0123456789"))
    # ASCII index: advance, left bearing, top bearing, width, height, data offset.
    index = bytearray(128 * 7)
    data = bytearray()
    for c in alphabet:
        mask, (left, top) = font.getmask2(c, mode="L", anchor="ls")
        width, height = mask.size
        advance = round(font.getlength(c))
        if c.isdigit():
            left += (digit_width - advance) // 2
            advance = digit_width
        offset = ord(c) * 7
        index[offset:offset + 5] = bytes([advance, left % 256, top % 256, width, height])
        index[offset + 5:offset + 7] = len(data).to_bytes(2, "little")
        alpha = [(level + 8) // 17 for level in mask]
        alpha.append(0)
        data.extend(a << 4 | b for a, b in zip(alpha[::2], alpha[1::2]))
    (output / (name + ".bin")).write_bytes(index + data)


generate("clock", 69, "0123456789:-")
generate("seconds", 28, "0123456789:. /")
generate("label", 19, "".join(map(chr, range(32, 127))))
generate("small", 15, "".join(map(chr, range(32, 127))))
generate("timer", 54, "0123456789:.")
