#!/usr/bin/env python3
"""Read-only CLI queries and targeted launches in disposable profiles."""
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import time

spec = importlib.util.spec_from_file_location('shelf', Path(__file__).with_name('smoke-shelf.py'))
s = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s)
binary = Path(os.environ.get('BOTUI_BINARY', s.ROOT / 'target/debug/botui')).resolve()

with tempfile.TemporaryDirectory(prefix='botui-launch-') as name:
    root = Path(name)
    md = root / 'Chapter test.md'
    md.write_text('# Introduction\n\n' + 'Long filler paragraph.\n\n' * 90
                  + '# Destination\n\nThe requested passage.\n\n' + 'More text.\n\n' * 50)
    pdf = root / 'three.pdf'
    pdf.write_bytes(s.pdf())
    env = dict(HOME=name, PATH=os.environ['PATH'], LC_ALL='C.UTF-8')
    def run(*args, ok=True):
        result = subprocess.run([binary, *args], text=True, capture_output=True, env=env, timeout=15)
        assert (result.returncode == 0) == ok, (args, result.stderr)
        return result.stdout if ok else result.stderr

    assert run('--toc',md).splitlines() == ['1\tIntroduction','2\tDestination']
    assert 'Pages: 3' in run('--info',pdf)
    assert 'Format: Markdown' in run('--info',md)
    assert not (root/'.config/botui').exists() and not (root/'.local/state/botui').exists()
    assert 'outside' in run('--page','4',pdf, ok=False)
    assert 'Unknown chapter' in run('--chapter','45',md, ok=False)
    assert 'text book' in run('--no-images',pdf, ok=False)
    def read(args, expected):
        t = s.Terminal(root,binary,args=list(map(str,args)))
        try:
            t.see(expected)
            t.keys('Space','q')
            for _ in range(150):
                if t.run('has-session','-t','shelf',required=False).returncode:
                    break
                time.sleep(.03)
            else:
                raise AssertionError('The reader did not exit')
        finally:
            t.run('kill-server',required=False)

    read(['--page','2',pdf], '2 / 3')
    read(['--no-images','--chapter','2',md], 'The requested passage.')
    read(['--chapter','Destination',md], 'The requested passage.')
    read([md], 'Introduction')
    read([pdf], '1 / 3')
    print('PASS inspect without state, validate destinations, open page and chapter, preserve resume')
