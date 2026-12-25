#!/usr/bin/env python3
"""Cite a real selection and follow its local link from a fresh process."""
import os
from pathlib import Path
import re
import runpy
import subprocess
import tempfile

fixture = runpy.run_path(str(Path(__file__).with_name('smoke-pdf-search.py')))
binary = fixture['BINARY']
Terminal = fixture['s'].Terminal


def check(root, kind):
    home = root / kind
    home.mkdir()
    path = home / ('Study.' + kind)
    if kind == 'pdf':
        path.write_bytes(fixture['pdf']([b'', b'BT /F1 18 Tf 30 740 Td (Passage bravo) Tj ET', b'']))
        args, visible = ['--page', '2', str(path)], '2 / 3'
    else:
        path.write_text('<FictionBook><description><title-info><book-title>Collected works</book-title>'
                        '<author><first-name>Alex</first-name><last-name>Forest</last-name></author>'
                        '</title-info></description><body><section><p>Passage bravo</p>'
                        + '<p>Further reading.</p>' * 120 + '</section></body></FictionBook>')
        args, visible = [str(path)], 'Passage bravo'
    t = Terminal(home, binary, args=args)
    try:
        t.see(visible)
        t.keys('Space', 'c')
        t.see('NORMAL')
        t.keys('v', 'i', 'w', 'Space', 'a', 'n')
        t.see('Ctrl+S Save')
        t.type('My private comment')
        t.keys('C-s')
        t.see('Annotation saved')
        t.keys('Space', 'a', 'a')
        t.see('[C Cite]')
        t.keys('c')
        t.see('Copied to clipboard')
        clip = (home / 'copied').read_text()
        assert clip.startswith('> Passage\n') and 'private comment' not in clip, clip
        assert str(home) not in clip, clip
        if kind == 'pdf':
            assert 'Study · p. 2' in clip, clip
        else:
            assert 'Alex Forest' in clip and 'Collected works' in clip, clip
        link = re.search(r'\((botui://open/[a-f0-9]{64})\)$', clip)[1]
    finally:
        t.run('kill-server', required=False)
    t = Terminal(home, binary, args=['--open', link])
    try:
        t.see(visible)
        t.run('resize-window', '-t', 'shelf', '-x', '55', '-y', '15')
        t.wait('return after reflow', lambda f: len(f.splitlines()) == 15 and visible in f)
        if kind == 'fb2':
            t.keys('Space', 'a', 'r')
            t.see('My private comment')
    finally:
        t.run('kill-server', required=False)
    def error(value, message):
        p = subprocess.run([binary, '--open', value], env=t.env, text=True,
                           capture_output=True, timeout=10)
        assert p.returncode and message in p.stderr, (p.returncode, p.stderr)
    error(link + '/../x', 'Invalid BOTUI')
    original = path.read_bytes()
    path.write_bytes(original + b'\n')
    error(link, 'file has changed')
    path.write_bytes(original)
    next((home / 'state/botui/positions').glob('*.notes')).write_text('[]')
    error(link, 'removed')
    print('PASS citation, reflow, unavailable note, invalid link and changed edition', kind)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='botui-citations-') as name:
        root = Path(name)
        for helper in ('xclip', 'xsel', 'wl-copy', 'pbcopy'):
            p = root / helper
            p.write_text('#!/bin/sh\ncat > "$HOME/copied"\n')
            p.chmod(0o755)
        os.environ['PATH'] = str(root) + os.pathsep + os.environ['PATH']
        for kind in ('fb2', 'pdf'):
            check(root, kind)
