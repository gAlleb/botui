#!/usr/bin/env python3
"""Check read-only comments at the text and PDF cursors and in Visual mode."""
import runpy
import tempfile
from pathlib import Path

search = runpy.run_path(str(Path(__file__).with_name('smoke-pdf-search.py')))


def check(root, kind):
    profile = root / kind
    profile.mkdir()
    book = profile / ('preview.' + kind)
    if kind == 'pdf':
        book.write_bytes(search['pdf']([b'BT /F1 18 Tf 30 740 Td (Alpha bravo charlie) Tj ET']))
    else:
        book.write_text('<FictionBook><body><section><p>Alpha bravo charlie</p></section></body></FictionBook>')
    t = search['s'].Terminal(profile, search['BINARY'], args=[str(book)])
    try:
        t.see('1 / 1' if kind == 'pdf' else 'Alpha bravo')
        t.keys('Space', 'c')
        t.see('NORMAL')
        t.keys('v', 'i', 'w', 'Space', 'a', 'n')
        t.see('Ctrl+S Save')
        t.type('Beginning ' + 'A long comment wraps across narrow lines. ' * 10 + 'LastWord')
        t.keys('C-s')
        t.see('Annotation saved')
        notes = next((profile/'state/botui/positions').glob('*.notes'))
        saved = notes.read_bytes()
        t.keys('Space', 'a', 'r')
        t.see('Comment preview')
        t.run('resize-window', '-t', 'shelf', '-x', '42', '-y', '12')
        frame = t.wait('Wrapped preview at 42 columns', lambda f: len(f.splitlines()) == 12
                       and 'Beginning' in f and '[ Close ]' in f)
        assert 'Ctrl+S' not in frame and 'LastWord' not in frame, frame
        t.keys('PageDown', 'PageDown')
        t.see('LastWord')
        t.keys('Escape')
        t.wait('Cursor restored', lambda f: 'Comment preview' not in f and 'NORMAL' in f)
        t.keys('v', 'i', 'w')
        t.see('VISUAL')
        t.keys('Space', 'a', 'r')
        t.see('Beginning')
        t.keys('Enter')
        t.see('VISUAL')
        assert notes.read_bytes() == saved, 'Reading the comment changed its annotation'
        print('PASS read-only comment preview', kind, flush=True)
    finally:
        t.run('kill-server', required=False)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='botui-preview-') as tmp:
        for kind in ('fb2', 'pdf'):
            check(Path(tmp), kind)
