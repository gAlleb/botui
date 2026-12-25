#!/usr/bin/env python3
"""Exercise Foot/Sixel PDF/comic repaint and selection inside typeset book formulas."""
import base64, fcntl, importlib.util, os, pty, re, select, signal, struct, sys, tempfile, termios, time, zipfile
from contextlib import contextmanager
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('shelf', ROOT / 'scripts/smoke-shelf.py')
shelf = importlib.util.module_from_spec(spec); spec.loader.exec_module(shelf)
SIXEL = re.compile(rb'\x1bP[^q\x1b]*q')
RASTERS = re.compile(rb'\x1bP[^q\x1b]*q([^\x1b]*)\x1b\\')


@contextmanager
def sixel_terminal(binary, book, root, isolate_clipboard=False, keys_during_query=None, resize_during_query=False):
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), XDG_STATE_HOME=str(root), XDG_CACHE_HOME=str(root), TERM='foot')
    if isolate_clipboard:
        env["PATH"] = ""  # Capture OSC 52 in this private PTY.
    for key in ('TMUX', 'STY', 'NO_COLOR', 'TERM_PROGRAM', 'KITTY_WINDOW_ID'): env.pop(key, None)
    child, terminal = pty.fork()
    if child == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 120, 1200, 800))
        os.execve(str(binary), [str(binary), str(book)], env)
    injected = False
    def collect(timeout=12, image=False, until=None):
        nonlocal injected
        data=bytearray(); start=last=time.monotonic(); tail=b''
        while time.monotonic()-start < timeout:
            if select.select([terminal],[],[],.01)[0]:
                chunk=os.read(terminal,262144);data.extend(chunk);last=time.monotonic()
                query=tail+chunk
                if b'\x1b]10;?' in query: os.write(terminal,b'\x1b]10;rgb:dddd/dddd/dddd\x07')
                if b'\x1b]11;?' in query: os.write(terminal,b'\x1b]11;rgb:2222/2222/2222\x07')
                if keys_during_query is None:
                    if b'\x1b[c' in query: os.write(terminal,b'\x1b[?62;4c')
                    if b'\x1b[5n' in query: os.write(terminal,b'\x1b[6;20;10t\x1b[0n')
                elif not injected and b'\x1b[5n' in query:
                    injected = True
                    if resize_during_query:
                        # New grid/pixel dimensions include padding, so the
                        # original query's 10×20 cell metrics cannot be reused.
                        geometry = struct.pack('HHHH', 38, 132, 132 * 14 + 1, 38 * 24)
                        fcntl.ioctl(terminal, termios.TIOCSWINSZ, geometry)
                    os.write(terminal, keys_during_query)
                if until and until in data:
                    return bytes(data)
                tail=query[-5:]
            elif not until and data.rfind(b'\x1b[?2026l') > data.rfind(b'\x1b[?2026h') and time.monotonic()-last > .25 and (not image or SIXEL.search(data)):
                return bytes(data)
        raise AssertionError('Sixel frame did not finish')
    def send(keys, image=False, until=None): os.write(terminal,keys);return collect(image=image, until=until)
    try:
        yield collect, send
    finally:
        os.kill(child, signal.SIGTERM)
        os.waitpid(child, 0)
        os.close(terminal)


def check(binary, comic):
    with tempfile.TemporaryDirectory(prefix='botui-sixel-') as temp:
        root = Path(temp); (root/'botui').mkdir()
        (root/'botui/config.toml').write_text('zen=true\nzen_progress=false\nreading_layout="spread"\nscan_gap=0\nopaque_background=true\nscan_theme="original"\n')
        book = root / ('pages.cbz' if comic else 'pages.pdf')
        if comic:
            with zipfile.ZipFile(book, 'w') as archive:
                for i in range(3): archive.writestr(f'{i}.png', shelf.ORIGINAL_COVER)
        else: book.write_bytes(shelf.pdf(True))
        with sixel_terminal(binary, book, root) as (collect, send):
            initial = collect(image=True)
            assert SIXEL.search(initial), 'Sixel was not selected'
            # Full-height rasters must not scroll Foot after their final band.
            zoom = send(b'=', image=True)
            pan = send(b'\x1b[B')
            assert b'Rendering page' not in zoom + pan, 'Zoom erased the readable spread with a loading label'
            assert SIXEL.search(zoom), 'Zoom never produced a new page image'
            for frame in [initial, zoom, pan]:
                rasters = RASTERS.findall(frame)
                assert all(not raster.endswith((b'-', b'$')) for raster in rasters), 'Trailing sixel cursor commands scroll the spread'
            smaller = send(b'-', image=True)
            assert b'Rendering page' not in smaller, 'Zooming out erased the readable spread'
            send(b' r0')
            title=b'Comic background' if comic else b'Page theme'
            assert title in send(b' t')
            for keys in ((b'\x1b[B', b'\x1b[B') if comic else (b']', b']')):
                preview=send(keys, image=not comic)
                assert title in preview and b'Cancel' in preview, 'Incomplete popup repaint'
                if comic: assert not SIXEL.search(preview), 'Background resent unchanged comic pixels'
                else:
                    assert SIXEL.search(preview), 'PDF preview did not change pixels'
                    for frame in preview.split(b'\x1b[?2026h')[1:]:
                        if SIXEL.search(frame): assert title in frame and b'Cancel' in frame, 'Image erased the dialog'
            assert SIXEL.search(send(b'\x1b')), 'Closing the popup did not restore its covered pixels'
            print('PASS Sixel', 'comic background' if comic else 'PDF preview', 'and complete popup restoration', flush=True)


def check_formula_turn(binary):
    with tempfile.TemporaryDirectory(prefix='botui-formula-turn-') as name:
        root = Path(name)
        (root / 'botui').mkdir()
        (root / 'botui/config.toml').write_text(
            'zen=true\nzen_progress=false\nreading_layout="single"\nparagraph_spacing=1\n')
        book = root / 'Next.md'
        book.write_text('Opening paragraph.\n\n' * 24 + 'XYZXYZXYZ\n\n$$\n\\frac{71}{293}\n$$\n')
        with sixel_terminal(binary, book, root) as (collect, send):
            start = collect()
            assert b'Opening' in start and b'XYZXYZXYZ' not in start and not SIXEL.search(start)
            turn = send(b'\x1b[C', image=True)
            frames = turn.split(b'\x1b[?2026l')
            first = next(frame for frame in frames if b'XYZXYZXYZ' in frame)
            assert RASTERS.search(first), 'Formula missing from the first frame after a page turn'
            print('PASS next formula ready when the new page first appears', flush=True)


def check_formula(binary, kind):
    with tempfile.TemporaryDirectory(prefix='botui-formula-') as temp:
        root = Path(temp)
        (root / 'botui').mkdir()
        (root / 'botui/config.toml').write_text('zen=true\nzen_progress=false\nreading_layout="scroll"\n')
        book = root / ('Fraction.md' if kind == 'md' else 'Fraction.epub')
        if kind == 'epub':
            book.write_bytes(shelf.epub('<math xmlns="http://www.w3.org/1998/Math/MathML" display="block">'
                                        '<mfrac><mn>71</mn><mn>293</mn></mfrac></math>'))
        elif kind == 'epub-tex':
            book.write_bytes(shelf.epub(r'<span class="math display">\[\frac{71}{293}\]</span>'))
        else:
            book.write_text('# Formula\n\n$$\n\\frac{71}{293}\n$$\n')

        def copied(frame):
            match = re.search(rb'\x1b]52;c;([A-Za-z0-9+/=]*)\x07', frame)
            assert match, 'No text reached the private terminal clipboard'
            return base64.b64decode(match[1]).decode()

        with sixel_terminal(binary, book, root, isolate_clipboard=True) as (collect, send):
            initial = collect(image=True)
            bitmap = RASTERS.search(initial)
            assert bitmap
            # No other illustrations exist. Locate the actual Sixel origin in
            # the terminal stream. In the 10×20 grid the three denominator
            # digits each occupy one cell directly below the numerator.
            origins = re.findall(rb'\x1b\[(\d+);(\d+)H', initial[:bitmap.start()])
            y, x = map(int, origins[-1])
            y += 1
            send(f'\x1b[<0;{x+1};{y}M'.encode(), image=True)
            send(f'\x1b[<32;{x+2};{y}M'.encode(), image=True)
            send(f'\x1b[<0;{x+2};{y}m'.encode())
            assert (actual := copied(send(b' ay'))) == '93', (kind, actual)

            send(b'\x1b')
            send(f'\x1b[<0;{x};{y}M'.encode())
            send(f'\x1b[<32;{x+1};{y}M'.encode())
            send(f'\x1b[<0;{x+2};{y}m'.encode())
            assert (actual := copied(send(b' ay'))) == '293', (kind, actual)

            send(b'\x1b')
            send(b' c')
            send(b'/')
            send(b'93')
            send(b'\r')
            assert (actual := copied(send(b'vly'))) == '93', (kind, actual)
            print('PASS Sixel', kind, 'partial denominator selection, copy, Vim and search', flush=True)


def check_delayed_graphics_reply(binary, resize=False):
    with tempfile.TemporaryDirectory(prefix='botui-delayed-graphics-') as temp:
        root = Path(temp)
        book = root / 'Formula.md'
        book.write_text(r'$$\frac{71}{293}$$' + '\n')
        with sixel_terminal(binary, book, root, keys_during_query=b'\x1bOP', resize_during_query=resize) as (collect, send):
            # Open F1 while the terminal is still silent. Only *after* seeing
            # the guide do we answer the pending query and return to the book.
            collect(until=b'Find a key or action')
            reply_and_close = b'\x1b[?62;4c\x1b[6;20;10t\x1b[0n\x1b'
            if resize:
                send(reply_and_close, until=b'\x1b[5n')
                restored = send(b'\x1b[?62;4c\x1b[6;24;14t\x1b[0n', image=True)
            else:
                restored = send(reply_and_close, image=True)
            assert RASTERS.search(restored), 'Delayed reply did not enable the formula image'
            print('PASS input opens F1 during the graphics query and a late reply renders the formula',
                  '(resized)' if resize else '(original size)', flush=True)


def check_formula_settings(binary):
    with tempfile.TemporaryDirectory(prefix='botui-formula-settings-') as temp:
        root = Path(temp)
        (root / 'botui').mkdir()
        (root / 'botui/config.toml').write_text('math_rendering="text"\n')
        book = root / 'Formula.md'
        book.write_text(r'$$\frac{71}{293}$$' + '\n')
        with sixel_terminal(binary, book, root) as (collect, send):
            assert not SIXEL.search(collect())

            def select(option_keys):
                send(b'\x1bOQ')  # F2, then Reader
                settings = send(b'\x1b[C')
                label = settings.index(b'Display formulas')
                row, col = re.findall(rb'\x1b\[(\d+);(\d+)H', settings[:label])[-1]
                mouse = b'\x1b[<0;' + col + b';' + row
                picker = send(mouse + b'M' + mouse + b'm')
                assert b'Graphics' in picker and b'Back' in picker
                send(option_keys + b'\r')

            select(b'jj')  # Inherited Text → Graphics
            assert SIXEL.search(send(b'\x1b', image=True))
            select(b'j')  # Graphics → Text
            text = send(b'\x1b')
            assert b'293' in text and not SIXEL.search(text), 'F2 did not restore the text formula'
            print('PASS F2 changes the visible formula between text and graphics without reopening', flush=True)


if __name__ == '__main__':
    binary=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else ROOT/'target/debug/botui'
    for comic in (False, True): check(binary,comic)
    for kind in ('epub', 'epub-tex', 'md'): check_formula(binary, kind)
    check_formula_turn(binary)
    check_formula_settings(binary)
    check_delayed_graphics_reply(binary)
    check_delayed_graphics_reply(binary, resize=True)
