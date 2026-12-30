"""Turns the file in which Xvfb keeps its display, of the kind XWD, into a PNG.

usage: picture.py XWD PNG. Without a tool for it, as those bring fonts along.
"""

import struct
import sys
import zlib

data = open(sys.argv[1], "rb").read()
header = struct.unpack(">25I", data[:100])
size, width, height, bits, line, colors = (header[at] for at in (0, 4, 5, 11, 12, 19))
assert bits == 32, "the display has to have a depth of 24"
pixels = data[size + colors * 12 :]
rows = bytearray()
for y in range(height):
    row = pixels[y * line : y * line + width * 4]
    rgb = bytearray(width * 3)
    # Each is blue, green, red, and one byte of nothing.
    rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
    rows += b"\0" + rgb


def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))


with open(sys.argv[2], "wb") as png:
    png.write(b"\x89PNG\r\n\x1a\n")
    png.write(chunk(b"IHDR", struct.pack(">2I5B", width, height, 8, 2, 0, 0, 0)))
    png.write(chunk(b"IDAT", zlib.compress(bytes(rows))))
    png.write(chunk(b"IEND", b""))
