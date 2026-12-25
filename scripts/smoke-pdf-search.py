#!/usr/bin/env python3
"""PDF occurrence navigation, raster highlights, offscreen reveal and Vim cursor."""
import importlib.util
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

spec = importlib.util.spec_from_file_location('shelf', Path(__file__).with_name('smoke-shelf.py'))
s = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s)
BINARY = Path(os.environ.get('BOTUI_BINARY', s.ROOT / 'target/debug/botui')).resolve()


def pdf(contents):
    kids = ' '.join(f'{3 + 2 * i} 0 R' for i in range(len(contents)))
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>', f'<< /Type /Pages /Count {len(contents)} /Kids [{kids}] >>'.encode()]
    for i, content in enumerate(contents):
        objects.append(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Contents {4 + i * 2} 0 R >>'.encode())
        objects.append(f'<< /Length {len(content)} >>\nstream\n'.encode() + content + b'\nendstream')
    data = bytearray(b'%PDF-1.4\n'); offsets = [0]
    for i, obj in enumerate(objects, 1):
        offsets.append(len(data)); data.extend(f'{i} 0 obj\n'.encode() + obj + b'\nendobj\n')
    offset = len(data); data.extend(f'xref\n0 {len(offsets)}\n0000000000 65535 f \n'.encode())
    for pos in offsets[1:]:
        data.extend(f'{pos:010} 00000 n \n'.encode())
    data.extend(f'trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n'.encode())
    return data


def check(root, mode, fallback=False, zoom=100, rotate=False, gap=0):
    d = root / (mode + ('-fallback' if fallback else '') + f'-{zoom}-{rotate}-{gap}')
    (d / 'config/botui').mkdir(parents=True)
    (d / 'config/botui/config.toml').write_text(
        f'reading_layout = "{mode}"\nscan_zoom = {zoom}\nscan_scroll_gap = {gap}\n')
    book = d / 'search.pdf'
    book.write_bytes(pdf([
        b'BT /F1 18 Tf 30 740 Td (lighthouse alpha lighthouse bravo) Tj 0 -600 Td (lighthouse charlie) Tj ET',
        b'',
        b'BT /F1 18 Tf 30 300 Td (lighthouse delta) Tj ET',
    ]))
    helpers = d / 'bin'; helpers.mkdir()
    for name in ['wl-copy', 'xclip', 'xsel', 'pbcopy']:
        p = helpers / name; p.write_text('#!/bin/sh\n/bin/cat > "$HOME/copied"\n'); p.chmod(0o755)
    if fallback:
        for name in ['python3']:
            (helpers / name).symlink_to(shutil.which(name))
    path = str(helpers) + ('' if fallback else os.pathsep + os.environ['PATH'])
    t = s.Terminal(d, Path('/usr/bin/env'), args=['TERM=xterm', 'COLORTERM=', 'PATH=' + path, str(BINARY), str(book)])
    def raster():
        capture = t.run('capture-pane', '-p', '-e', '-t', 'shelf').stdout
        return '\n'.join(row for row in capture.splitlines()[:-3] if '▀' in row or '▄' in row)
    def highlight():
        # Compare the highlighted PDF cells. A sharper Poppler raster may arrive
        # between frames and change the grayscale antialiasing of unrelated text.
        capture = t.run('capture-pane', '-p', '-e', '-t', 'shelf').stdout
        colors = {38: False, 48: False}
        marked = []
        for y, row in enumerate(capture.splitlines()[:-3]):
            x = 0
            for piece in re.split(r'(\x1b\[[\d;]*m)', row):
                if piece.startswith('\x1b['):
                    codes = iter(int(v or 0) for v in piece[2:-1].split(';'))
                    for c in codes:
                        if c == 0:
                            colors = {38: False, 48: False}
                        elif c in (39, 49):
                            colors[c - 1] = False
                        elif c in (38, 48):
                            mode = next(codes)
                            if mode == 2:
                                r, g, b = next(codes), next(codes), next(codes)
                                colors[c] = r > g and g - b > 45
                            elif mode == 5:
                                next(codes)
                                colors[c] = False
                    continue
                for glyph in piece:
                    if glyph in '▀▄' and any(colors.values()):
                        marked.append((x, y))
                    x += 1
        if not marked:
            return None
        xs, ys = zip(*marked)
        return min(xs), min(ys), max(xs), max(ys)
    def match(i):
        t.see(f'Match {i} / 4')
        t.wait('Rendered found word', lambda f: 'Rendering' not in f and ('▀' in f or '▄' in f))
    def copied(expected):
        for _ in range(150):
            if (d / 'copied').exists() and (d / 'copied').read_text() == expected:
                return
            time.sleep(.025)
        raise AssertionError((expected, (d / 'copied').read_text() if (d / 'copied').exists() else 'nothing copied'))
    try:
        t.see('1 / 3')
        if rotate:
            t.keys('Space', 'r', 'r')
        t.keys('Space', 'f'); t.see('Find in text layer'); t.type('lighthouse'); t.keys('Enter'); match(1)
        t.wait('Search tint visible', lambda _: highlight())
        first = highlight()
        t.keys('F5'); t.see('Search results'); t.keys('Escape')
        t.wait('Closing results keeps the highlight', lambda _: highlight() == first)
        t.keys('Space', 'Escape')
        t.wait('Closing Space keeps the highlight', lambda _: highlight() == first)
        for key, hit in [('n', 2), ('N', 1), ('F3', 2), ('F4', 1)]:
            highlighted = raster()
            t.keys('Escape')
            t.wait('Search dismissed without a menu', lambda f: 'Match ' not in f and 'Find in text layer' not in f and ('▀' in f or '▄' in f) and raster() != highlighted)
            t.keys(key); match(hit)
        assert highlight() == first, 'Resuming search changed its original highlight or viewport'
        t.keys('F3'); match(2); second = highlight()
        assert first != second, 'Same-page matches did not change the raster highlight'
        t.keys('F4'); match(1)
        assert first == highlight(), 'Previous occurrence did not restore its position and highlight'
        t.keys('F3'); match(2)
        t.keys('F3'); match(3)
        t.wait('Lower match remains above the page gap', lambda _: highlight())
        assert highlight() != second
        t.keys('F3'); match(4); t.see('3 / 3')
        t.keys('F3'); match(1); t.see('1 / 3')
        # Ordinary search keys must cross pages and wrap in both directions.
        for key, hit in [('n', 2), ('n', 3), ('n', 4), ('n', 1), ('N', 4), ('n', 1)]:
            t.keys(key); match(hit)
        t.keys('F5'); t.see('Search results'); t.keys('End', 'Enter'); match(4); t.see('3 / 3')
        t.keys('Space', 'c'); t.see('NORMAL')
        t.keys('n'); match(1)
        t.keys('w', 'y', 'i', 'w'); copied('alpha')
        t.keys('b', 'n', 'w', 'y', 'i', 'w'); copied('bravo')
        t.keys('b', 'N', 'w', 'y', 'i', 'w'); copied('alpha')
        t.keys('b', 'n', 'n', 'w', 'y', 'i', 'w'); copied('charlie')
        # Manual movement past the middle hit changes the origin of the next search.
        t.keys('b', 'N', 'w', 'n', 'w', 'y', 'i', 'w'); copied('charlie')
        # Leave Vim as before, then dismiss search in ordinary reading.
        t.keys('Escape')
        highlighted = raster()
        t.keys('Escape')
        t.wait('Search hidden after leaving Vim', lambda _: raster() != highlighted)
        t.keys('n'); match(4)
        t.keys('Space', 'f'); t.see('Find in text layer'); t.keys('C-u'); t.type('absent-token'); t.keys('Enter'); t.see('No matches')
        print('PASS PDF', mode, 'GI' if fallback else 'pdftotext', zoom, 'rotated' if rotate else '', flush=True)
    finally:
        t.run('kill-server', required=False)


def check_large_text_layer(root):
    pdftotext = shutil.which('pdftotext')
    if pdftotext is None:
        print('SKIP dictionary search with oversized word boxes: pdftotext unavailable')
        return
    d = root / 'large-text-layer'
    helpers = d / 'bin'
    helpers.mkdir(parents=True)
    book = d / 'dictionary.pdf'
    contents = [b''] * 130
    contents[126] = b'BT /F1 18 Tf 30 740 Td (Agni first entry) Tj ET'
    contents[129] = b'BT /F1 18 Tf 30 740 Td (Agni second entry) Tj ET'
    book.write_bytes(pdf(contents))

    # A small output limit reproduces a dictionary whose full word boxes are
    # too large. Poppler still produces the real text and geometry of each page.
    wrapper = helpers / 'pdftotext'
    wrapper.write_text(f"""#!{sys.executable}
import subprocess
import sys
import time
from pathlib import Path
if '-bbox-layout' in sys.argv and '-f' in sys.argv and sys.argv[sys.argv.index('-f') + 1] == '127':
    Path('pending-geometry').touch()
    while not Path('release-geometry').exists():
        time.sleep(.01)
data = subprocess.check_output([{pdftotext!r}, *sys.argv[1:]])
if '-bbox-layout' in sys.argv and len(data) > 4096:
    sys.exit('word boxes exceed the test limit')
sys.stdout.buffer.write(data)
""")
    wrapper.chmod(0o755)
    path = str(helpers) + os.pathsep + os.environ['PATH']
    t = s.Terminal(d, Path('/usr/bin/env'), args=['PATH=' + path, str(BINARY), str(book)])
    try:
        t.see('1 / 130')
        t.keys('Space', 'f'); t.see('Find in text layer'); t.type('agni'); t.keys('Enter')
        t.wait('Refining the first match', lambda _: (d/'pending-geometry').exists())
        t.keys('F1')
        t.see('Keyboard shortcuts')
        (d/'release-geometry').touch()
        t.keys('Escape')
        t.see('Match 1 / 2'); t.see('127 / 130')
        t.keys('F5'); frame = t.see('Search results')
        assert 'Agni first entry' in frame and 'Agni second entry' in frame, frame
        t.keys('End', 'Enter'); t.see('Match 2 / 2'); t.see('130 / 130')
        t.keys('N'); t.see('Match 1 / 2'); t.see('127 / 130')
        print('PASS PDF dictionary search with oversized word boxes', flush=True)
    finally:
        t.run('kill-server', required=False)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='botui-pdf-search-') as tmp:
        check_large_text_layer(Path(tmp))
        check(Path(tmp), 'scroll', gap=32)
        for mode in ['single', 'spread', 'scroll']:
            check(Path(tmp), mode)
        gi = subprocess.run([sys.executable, '-I', '-c', "import gi, cairo; gi.require_version('Poppler', '0.18'); from gi.repository import Poppler"], capture_output=True)
        if gi.returncode == 0:
            check(Path(tmp), 'scroll', fallback=True)
        else:
            print('SKIP optional Poppler GI fallback: bindings unavailable')
        for mode in ['single', 'spread', 'scroll']:
            check(Path(tmp), mode, zoom=160, rotate=True)
