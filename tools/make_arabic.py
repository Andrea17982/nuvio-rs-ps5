"""Makes pkg/assets/arabic_*_ttf.h and pkg/nuvio_arabic.h from Noto Sans Arabic (needs fontTools).

    python tools/make_arabic.py NotoSansArabic[wdth,wght].ttf

stb_truetype does not read GSUB, so every joined shape gets its own code point: the ones
Unicode has for them (Arabic Presentation Forms).
"""
import io
import os
import sys
import unicodedata

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
KINDS = {"<isolated>": 0, "<final>": 1, "<initial>": 2, "<medial>": 3}
TAGS = {1: "fina", 2: "init", 3: "medi"}

letters, ligatures = {}, {}
for cp in list(range(0xFB50, 0xFC00)) + list(range(0xFE80, 0xFEFD)):
    parts = unicodedata.decomposition(chr(cp)).split()
    if len(parts) == 2 and parts[0] in KINDS:
        letters.setdefault(int(parts[1], 16), [0, 0, 0, 0])[KINDS[parts[0]]] = cp
    elif len(parts) == 3 and parts[1] == "0644" and parts[0] in KINDS:
        ligatures.setdefault(int(parts[2], 16), [0, 0])[KINDS[parts[0]]] = cp


def single_subst(font):
    """GSUB one-to-one replacements per feature."""
    out = {t: {} for t in TAGS.values()}
    gsub = font["GSUB"].table
    for rec in gsub.FeatureList.FeatureRecord:
        if rec.FeatureTag not in out:
            continue
        for li in rec.Feature.LookupListIndex:
            for st in gsub.LookupList.Lookup[li].SubTable:
                st = getattr(st, "ExtSubTable", st)
                if st.LookupType == 1:
                    for a, b in st.mapping.items():
                        out[rec.FeatureTag].setdefault(a, b)
    return out


def make(src, weight, name):
    font = instancer.instantiateVariableFont(TTFont(src), {"wght": weight, "wdth": 100})
    cmap = font.getBestCmap()
    subst = single_subst(font)
    extra, missing = {}, []
    for base, forms in letters.items():
        for kind, cp in enumerate(forms):
            if not cp or cp in cmap:
                continue
            glyph = cmap.get(base)
            glyph = glyph if kind == 0 else subst[TAGS[kind]].get(glyph)
            if glyph:
                extra[cp] = glyph
            elif base in cmap:
                missing.append(hex(cp))
    for table in font["cmap"].tables:
        if table.isUnicode():
            table.cmap.update({c: g for c, g in extra.items() if c < 0x10000})
    keep = set(range(0x600, 0x700)) | {c for f in letters.values() for c in f if c} | {c for f in ligatures.values() for c in f if c}
    opt = subset.Options(layout_features=[], hinting=False, notdef_outline=True, name_IDs=[0, 1, 2, 13, 14], drop_tables=["GSUB", "GPOS", "GDEF", "STAT"])
    s = subset.Subsetter(opt)
    s.populate(unicodes=keep)
    s.subset(font)
    b = io.BytesIO()
    font.save(b)
    data = b.getvalue()
    have = TTFont(io.BytesIO(data)).getBestCmap()
    lig = [hex(c) for f in ligatures.values() for c in f if c not in have]
    print(name, len(data), "bytes;", len(have), "characters; added", len(extra), "; missing", missing, "; ligatures missing", lig)
    with open(os.path.join(ROOT, "pkg", "assets", "arabic_%s_ttf.h" % name), "w", newline="\n") as f:
        f.write("/* Noto Sans Arabic, wght=%d, only the letters used here. Made by tools/make_arabic.py. SIL OFL 1.1. */\n" % weight)
        f.write("static const unsigned char g_nuvio_arabic_%s_ttf[%d] = {\n" % (name, len(data)))
        for i in range(0, len(data), 32):
            f.write(",".join(str(x) for x in data[i:i + 32]) + ",\n")
        f.write("};\n")


make(sys.argv[1], 400, "regular")
make(sys.argv[1], 600, "semibold")
with open(os.path.join(ROOT, "pkg", "nuvio_arabic.h"), "w", newline="\n") as f:
    f.write("/* Joined shapes of Arabic letters: alone, at the end, at the start, in the middle. Made by tools/make_arabic.py. */\n")
    f.write("typedef struct { unsigned short cp, form[4]; } ArLetter;\nstatic const ArLetter AR_LETTERS[] = {\n")
    for cp in sorted(letters):
        f.write("    {0x%04X, {%s}},\n" % (cp, ", ".join("0x%04X" % c if c else "0" for c in letters[cp])))
    f.write("};\n/* Lam followed by an Alef is one shape: alone, at the end. */\n")
    f.write("typedef struct { unsigned short alef, form[2]; } ArLamAlef;\nstatic const ArLamAlef AR_LAM_ALEF[] = {\n")
    for cp in sorted(ligatures):
        f.write("    {0x%04X, {0x%04X, 0x%04X}},\n" % (cp, *ligatures[cp]))
    f.write("};\n")
