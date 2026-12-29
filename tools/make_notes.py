"""Makes pkg/assets/notes_ttf.h, the music signs Inter does not have, from Noto Sans Symbols (needs fontTools).

    python tools/make_notes.py NotoSansSymbols[wght].ttf
"""
import io
import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

font = instancer.instantiateVariableFont(TTFont(sys.argv[1]), {"wght": 500})
s = subset.Subsetter(subset.Options(layout_features=[], hinting=False, notdef_outline=True, name_IDs=[0, 1, 2, 13, 14], drop_tables=["GSUB", "GPOS", "GDEF", "STAT"]))
s.populate(unicodes=range(0x2669, 0x2670))
s.subset(font)
b = io.BytesIO()
font.save(b)
data = b.getvalue()
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "pkg", "assets", "notes_ttf.h")
with open(out, "w", newline="\n") as f:
    f.write("/* Noto Sans Symbols, wght=500, only the music signs. Made by tools/make_notes.py. SIL OFL 1.1. */\n")
    f.write("static const unsigned char g_nuvio_notes_ttf[%d] = {\n" % len(data))
    for i in range(0, len(data), 32):
        f.write(",".join(str(x) for x in data[i:i + 32]) + ",\n")
    f.write("};\n")
print(len(data), "bytes", [hex(c) for c in TTFont(io.BytesIO(data)).getBestCmap()])
