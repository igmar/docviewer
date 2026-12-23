#!/usr/bin/env python3
"""Writes sample.pdf, the PDF test document: three pages of text in a
non-embedded standard font (Helvetica: pdf.js substitutes a bundled font),
bookmarks two levels deep, a link to a place on page 3 and a web link.
Plain PDF syntax, no dependencies: python3 make-sample.py"""
from pathlib import Path

objs: list[bytes] = []


def obj(body: str) -> int:
    objs.append(body.encode("latin-1"))
    return len(objs)


def stream(text: str) -> int:
    data = text.encode("latin-1")
    return obj(f"<< /Length {len(data)} >>\nstream\n{text}\nendstream")


font = obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
bold = obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>")
PAGES = 2 + 3 * 3 + 1  # the Pages tree: after 2 fonts and 3 x (content, page, spare)


def text(lines: list[tuple[str, int, int, int, str]]) -> str:
    out = []
    for face, size, x, y, s in lines:
        s = s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
        out.append(f"BT /{face} {size} Tf {x} {y} Td ({s}) Tj ET")
    return "\n".join(out)


pages_content = [
    [("F2", 24, 72, 720, "PDF sample document"),
     ("F1", 12, 72, 690, "Plain text on the first page, in Helvetica."),
     ("F1", 12, 72, 670, "Go to the summary on page three."),
     ("F1", 12, 72, 650, "Project site: https://example.com/docview")],
    [("F2", 18, 72, 720, "Chapter two"),
     ("F1", 12, 72, 690, "The second page holds the middle of the document."),
     ("F2", 14, 72, 400, "Details"),
     ("F1", 12, 72, 380, "A nested bookmark points here, halfway down.")],
    [("F2", 18, 72, 720, "Chapter three"),
     ("F1", 12, 72, 690, "Unique search phrase: quartz harbour lantern."),
     ("F2", 14, 72, 500, "Summary"),
     ("F1", 12, 72, 480, "The internal link on page one lands on this heading.")],
]

page_ids = []
for i, lines in enumerate(pages_content):
    content = stream(text(lines))
    annots = ""
    if i == 0:
        # Placeholder numbers; page 3's object number is known after this loop.
        annots = " /Annots [ANNOT_INTERNAL ANNOT_URI]"
    page_ids.append(obj(
        f"<< /Type /Page /Parent {PAGES} 0 R /MediaBox [0 0 612 792]"
        f" /Resources << /Font << /F1 {font} 0 R /F2 {bold} 0 R >> >> /Contents {content} 0 R{annots} >>"
    ))
    obj("<< >>")  # spare, keeps the numbering simple
assert len(objs) + 1 == PAGES, (len(objs), PAGES)
pages = obj(f"<< /Type /Pages /Kids [{' '.join(f'{p} 0 R' for p in page_ids)}] /Count {len(page_ids)} >>")
assert pages == PAGES

p1, p2, p3 = page_ids
internal = obj(f"<< /Type /Annot /Subtype /Link /Rect [72 665 300 682] /Border [0 0 0] /Dest [{p3} 0 R /XYZ 0 520 null] >>")
uri = obj("<< /Type /Annot /Subtype /Link /Rect [72 645 320 662] /Border [0 0 0] /A << /S /URI /URI (https://example.com/docview) >> >>")
objs[p1 - 1] = objs[p1 - 1].replace(b"ANNOT_INTERNAL", f"{internal} 0 R".encode()).replace(b"ANNOT_URI", f"{uri} 0 R".encode())

# Bookmarks: Chapter one, Chapter two > Details, Chapter three > Summary.
outlines = len(objs) + 1
o1, o2, o2a, o3, o3a = (outlines + n for n in range(1, 6))
obj(f"<< /Type /Outlines /First {o1} 0 R /Last {o3} 0 R /Count 5 >>")
obj(f"<< /Title (Chapter one) /Parent {outlines} 0 R /Next {o2} 0 R /Dest [{p1} 0 R /XYZ 0 792 null] >>")
obj(f"<< /Title (Chapter two) /Parent {outlines} 0 R /Prev {o1} 0 R /Next {o3} 0 R /First {o2a} 0 R /Last {o2a} 0 R /Count 1 /Dest [{p2} 0 R /XYZ 0 792 null] >>")
obj(f"<< /Title (Details) /Parent {o2} 0 R /Dest [{p2} 0 R /XYZ 0 420 null] >>")
obj(f"<< /Title (Chapter three) /Parent {outlines} 0 R /Prev {o2} 0 R /First {o3a} 0 R /Last {o3a} 0 R /Count 1 /Dest [{p3} 0 R /FitH 792] >>")
obj(f"<< /Title (Summary) /Parent {o3} 0 R /Dest [{p3} 0 R /XYZ 0 520 null] >>")
catalog = obj(f"<< /Type /Catalog /Pages {pages} 0 R /Outlines {outlines} 0 R /PageMode /UseOutlines >>")

out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
offsets = []
for n, body in enumerate(objs, 1):
    offsets.append(len(out))
    out += f"{n} 0 obj\n".encode() + body + b"\nendobj\n"
xref = len(out)
out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
out += b"".join(f"{o:010d} 00000 n \n".encode() for o in offsets)
out += f"trailer\n<< /Size {len(objs) + 1} /Root {catalog} 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
Path(__file__).with_name("sample.pdf").write_bytes(out)
print(f"sample.pdf: {len(out)} bytes, {len(page_ids)} pages")
