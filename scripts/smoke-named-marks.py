#!/usr/bin/env python3
"""Exercise cross-book bookmarks without a network or an existing library."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

shelf = runpy.run_path(str(Path(__file__).with_name('smoke-shelf.py')))
binary = Path(os.environ.get("BOTUI_BINARY", shelf['ROOT'] / "target/debug/botui")).resolve()


def start(*args):
    return shelf['Terminal'](root, binary, args=list(map(str, args)))


def save(args, visible, name):
    t = start(*args)
    try:
        t.see(visible)
        t.keys('Space', 'b', 'm')
        t.see('Name this bookmark')
        t.type(name)
        t.keys('Enter')
        t.see('Named bookmark saved')
    finally:
        t.run('kill-server', required=False)


with tempfile.TemporaryDirectory(prefix='botui-marks-') as name:
    root = Path(name)
    md = root / 'work.md'
    md.write_text('# Introduction\n\n' + 'Long filler paragraph.\n\n' * 90
                  + '# Destination\n\nThe requested passage.\n\n' + 'More text.\n\n' * 50)
    pdf = root / 'book.pdf'
    pdf.write_bytes(shelf['pdf']())
    save(['--chapter', '2', md], 'The requested passage.', 'A text mark')
    save(['--page', '2', pdf], '2 / 3', 'B PDF')
    file = root / 'state/botui/named-marks.json'
    assert len(json.loads(file.read_text())) == 2
    t = start('--marks')
    try:
        t.see('Named bookmarks')
        t.keys('Enter')
        t.see('The requested passage.')
        t.keys('Space', 'q')
        t.see('Named bookmarks')
        t.keys('Down', 'Enter')
        t.see('2 / 3')
        t.keys('Space', 'q')
        t.see('Named bookmarks')
        t.keys('Delete')
        assert 'B PDF' in t.see('Delete bookmark?')
        t.keys('Escape')
        t.see('Named bookmarks')
        assert len(json.loads(file.read_text())) == 2
    finally:
        t.run('kill-server', required=False)
    t = start('--mark', 'A text mark')
    try:
        t.see('The requested passage.')
        t.keys('Space', 'b', 'm')
        t.see('Name this bookmark')
        t.type('B PDF')
        t.keys('Enter')
        t.see('Replace named bookmark?')
        t.keys('Enter')
        t.see('The requested passage.')
        assert json.loads(file.read_text())['B PDF']['path'] == str(pdf)
    finally:
        t.run('kill-server', required=False)
    md.write_text('# Replacement\n\nDifferent book')
    for key, message in [('A text mark', 'file has changed'), ('missing', 'Unknown named')]:
        p = subprocess.run([binary, '--mark', key], env=t.env, text=True, capture_output=True, timeout=10)
        assert p.returncode and message in p.stderr, (p.returncode, p.stderr)
    print('PASS named bookmarks, return to list, direct jump, cancelled deletion and stale edition')
