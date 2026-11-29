#!/usr/bin/env python3
"""Visit a native book without starting it, pause it, then cancel and confirm a reset."""
from pathlib import Path
import importlib.util, os, tempfile, threading, tomllib
root=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("shelf",root/"scripts/smoke-shelf.py");s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
def position(frame, label):
    return next((row.index(label), y) for y, row in enumerate(frame.splitlines()) if label in row)

def exercise(tmp, f):
    url=f"http://127.0.0.1:{f.server_port}/reader"
    # Use a recording desktop handler; never open windows on the developer's desktop.
    opener=tmp/"xdg-open"
    opener.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> "$HOME/opened-covers"\n')
    opener.chmod(0o755)
    t=s.Terminal(tmp,Path("/usr/bin/env"),args=[f"PATH={tmp}:{os.environ['PATH']}",str(root/"target/debug/botui"),"--server",url])
    def opened(count):
        log=tmp/"opened-covers"
        t.wait("image handed to the configured viewer", lambda _: log.exists() and len(log.read_text().splitlines())>=count)
        return Path(log.read_text().splitlines()[count-1])
    try:
        s.login(t,url);t.run("resize-window","-t","shelf","-x","148","-y","38")
        frame=t.wait("Expanded Libraries",lambda a:"▾ 4 Libraries" in a and s.LIBRARIES[32] in a)
        t.click("4 Libraries",frame);t.wait("Click folds tree without changing the shelf",lambda a:"▸ 4 Libraries" in a and s.LIBRARIES[32] not in a and s.BOOK in a)
        t.keys("Right");t.see(s.LIBRARIES[32]);t.keys("Left","F6");t.see("▸ 4 Libraries")
        assert tomllib.loads((tmp/"config/botui/config.toml").read_text())["bookorbit"]["libraries_collapsed"]
        f.details_ready.clear()
        try:
            t.click(s.BOOK,t.see(s.BOOK))
            before = t.see("[A Collections]")
            assert "[X Reset reading state]" not in before
        finally:
            f.details_ready.set()
        after = t.see("[X Reset reading state]")
        for label in ["[R Read]", "[D Save offline]", "[C View cover]", "[L Reading log]", "[A Collections]"]:
            assert position(after, label) == position(before, label), label
        # The user can point at Collections just before the details arrive.
        t.click("[A Collections]", before)
        t.see("No personal collections yet")
        t.keys("Escape");t.see("[C View cover]")
        t.keys("F1")
        t.see("Keyboard shortcuts")
        t.keys("/")
        t.type("Space r v")
        t.see("Formatted / source")
        t.keys("Escape", "Escape")
        t.see("[C View cover]")
        assert not (tmp/"opened-covers").exists()
        # The halfblock thumbnail is rendered only in the card's cover column.
        t.click("▀",t.see("▀"))
        cover=opened(1)
        assert cover.suffix==".png" and cover.read_bytes()==s.ORIGINAL_COVER
        t.wait("card is still on the shelf",lambda frame:"Editions" in frame)
        t.keys("c")
        assert opened(2)==cover
        assert not any(path.endswith("/serve") for _,path,_ in f.requests)
        t.keys("Escape")
        t.keys("2")
        reading = t.wait("Current shelf is ready", lambda frame:
                         "Currently reading  ·  1" in frame and s.OTHER_BOOK in frame)
        t.click(s.OTHER_BOOK, reading)
        t.see("Harbor Press");t.see("Beacon #2");t.see("37% read");t.see("northern lighthouse")
        t.click("[C View cover]",t.see("[C View cover]"))
        art=opened(3).read_bytes()
        assert art.startswith(b"\x89PNG") and int.from_bytes(art[16:20],"big")==720
        t.click("[I Synopsis]",t.see("[I Synopsis]"));t.see("[ Close ]");t.keys("Escape")
        for which, label, title in (("Down", "In series · Beacon", "Beacon  ·  2"), (None, "By author · Марина Лоцман", "Марина Лоцман  ·  2")):
            t.click("[B Related books]",t.see("[B Related books]"));t.see(label)
            if which: t.keys(which)
            t.keys("Enter");t.see(title)
            t.click(s.BOOK,t.see(s.BOOK));t.see("[I Synopsis]")
            t.keys("Escape");t.see(title);t.keys("Escape");t.see("37% read");t.see("[H Put on hold]")
        t.click("[L Reading log]",t.see("[L Reading log]"))
        t.see("30 sessions · 5h 0m");t.see("2026-10-30 12:00 UTC");t.keys("End")
        frame=t.see("2026-10-01 12:00 UTC")
        t.click("2026-10-01 12:00 UTC",frame);t.see("Source    koreader");t.see("2026-10-01 12:10 UTC")
        t.keys("Escape");t.see("30 sessions");t.keys("Escape");t.see("Editions")
        assert not f.saved and not any(path.endswith('/serve') for _,path,_ in f.requests)
        reading = t.see("[H Put on hold]")
        t.click("[H Put on hold]",reading);t.see("Reading status: On hold")
        paused = t.see("[H Resume reading]")
        assert position(reading, "[H Put on hold]") == position(paused, "[H Resume reading]")
        for label in ["[X Reset reading state]", "[I Synopsis]", "[A Collections]", "[B Related books]"]:
            assert position(reading, label) == position(paused, label), label
        t.keys("Escape");t.wait("Paused title is gone from Currently reading",lambda a:"Currently reading" in a and s.OTHER_BOOK not in a)
        t.keys("1");t.click(s.OTHER_BOOK,s.all_books(t));t.see("[H Resume reading]");t.keys("h");t.see("Reading status: Reading")
        t.keys("x");t.see("cannot be undone.");t.keys("Enter");t.see("Editions");assert f.statuses[201]=="reading"
        t.keys("x");t.see("cannot be undone.");t.keys("Right","Enter");t.see("Reading state reset.");assert f.statuses[201]=="unread"
        t.keys("l");t.see("No reading sessions recorded");t.keys("Escape");t.see("Editions")
        t.keys("2");t.wait("Reset title absent",lambda a:"Currently reading" in a and s.OTHER_BOOK not in a)
        assert len([v for v in f.requests if v[1].endswith('/reset-reading-state')])==1
        s.quit_shelf(t)
    finally:t.run("kill-server",required=False)
if __name__=="__main__":
    with tempfile.TemporaryDirectory(prefix="botui-card-") as d,s.Fixture(False) as f:
        th=threading.Thread(target=f.serve_forever,daemon=True);th.start()
        try:exercise(Path(d),f)
        finally:f.shutdown();th.join()
    print("Passed folding navigation, stable card buttons through metadata arrival and pause/resume, and explicit reading reset.")
