#!/usr/bin/env python3
"""Use the actual reader and HTTP API for bidirectional annotation reconciliation."""
import importlib.util, json, os, threading, time
from pathlib import Path
import tempfile
from urllib.parse import urlsplit
spec=importlib.util.spec_from_file_location('shelf',Path(__file__).with_name('smoke-shelf.py'))
s=importlib.util.module_from_spec(spec);spec.loader.exec_module(s)
BINARY=Path(os.environ.get('BOTUI_BINARY',s.ROOT/'target/debug/botui')).resolve()
BASE=s.API+'/books/200/annotations'
class Handler(s.Handler):
    def do_GET(self):
        if urlsplit(self.path).path==BASE:
            assert self.headers.get('Authorization')==f'Bearer {self.server.token}'
            self.server.annotation_reads+=1
            return self.reply(503,{'message':'offline'}) if self.server.offline else self.reply(200,self.server.annotations)
        return super().do_GET()
    def do_POST(self):
        if self.path==BASE:
            body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            assert body['bookFileId'] in (301,303)
            assert (body.get('cfi') is not None) != (body.get('pdf') is not None)
            self.server.next_id+=1
            a=dict(id=self.server.next_id,cfi=body.get('cfi'),pdf=body.get('pdf'),jumpFileId=body['bookFileId'],text=body['text'],color=body['color'],style=body['style'],note=body['note'],updatedAt=None)
            self.server.annotations.append(a)
            return self.reply(201,a)
        return super().do_POST()
    def do_PATCH(self):
        if self.path.startswith(BASE+'/'):
            body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            assert set(body)=={'color','note'}
            a=next(a for a in self.server.annotations if a['id']==int(self.path.rsplit('/',1)[1]))
            a.update(body);return self.reply(200,a)
        return super().do_PATCH()
    def do_DELETE(self):
        if self.path.startswith(BASE+'/'):
            ident=int(self.path.rsplit('/',1)[1]);self.server.annotations[:]=[a for a in self.server.annotations if a['id']!=ident]
            return self.reply(204,b'',mime='text/plain')
        return super().do_DELETE()
def wait(label,predicate):
    end=time.monotonic()+25
    while time.monotonic()<end:
        if predicate():return
        time.sleep(.08)
    raise AssertionError(label)
def state(tmp):
    paths=list((tmp/'state/botui/positions').glob('*.notes'))
    if not paths:return None,None
    return paths[0],json.loads(paths[0].read_text())
def notebook(v):
    # The single-account fixture must use exactly one scoped notebook.
    if not v or not isinstance(v, dict):return {'notes':v or []}
    assert not v['notes'] and len(v['profiles'])==1, v
    return next(iter(v['profiles'].values()))
def notes(tmp):
    _,v=state(tmp);return notebook(v)['notes']
def sync_now(t):
    t.keys('Escape','Space','a','s');t.see('BookOrbit annotations')
    t.keys('End','Up','Enter')
with tempfile.TemporaryDirectory(prefix='botui-annotation-sync-') as temp,s.Fixture(False) as server:
    tmp=Path(temp);server.RequestHandlerClass=Handler;server.annotations=[];server.next_id=0;server.offline=False;server.annotation_reads=0
    formula = '<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><mfrac><mn>123</mn><mi>𝛼QWERZ</mi></mfrac></math>'
    server.files[301] = ("epub", "application/epub+zip", s.epub(formula + '<p>Light<span style="display:none">HIDDEN</span>house</p>'))
    threading.Thread(target=server.serve_forever,daemon=True).start()
    url=f'http://127.0.0.1:{server.server_port}/reader';t=s.Terminal(tmp,BINARY,url)
    try:
        s.login(t,url);t.keys('Enter');t.click('EPUB',s.formats(t));t.see(s.EPUB_MARK)
        # A background sync must not open text controls or require Escape to read.
        wait('initial annotation sync fetched',lambda:server.annotation_reads>0)
        time.sleep(.4)
        frame=t.run('capture-pane','-p','-t','shelf').stdout
        assert 'BookOrbit annotations synchronized' not in frame and '[Esc Read]' not in frame,frame
        t.keys('Space','a','s');t.see('BookOrbit annotations synchronized');t.keys('Escape')
        # Select a word and save using the real annotation editor.
        frame=t.see('показаны');row,line=next((i,l) for i,l in enumerate(frame.splitlines(),1) if 'показаны' in l);x=line.index('показаны')+1
        seq=(f'\x1b[<0;{x};{row}M\x1b[<0;{x};{row}m')*2
        t.run('set-buffer','-b','mouse',seq);args=['paste-buffer','-d','-r','-b','mouse','-t','shelf']
        if t.run(*args,'-S',required=False).returncode:t.run(*args)
        t.see('SELECT');t.keys('Space','a','h');t.see('Highlight');t.keys('2','Enter');t.see('Annotation saved')
        wait('local highlight uploaded',lambda:len(server.annotations)==1)
        assert server.annotations[0]['text']=='показаны' and server.annotations[0]['color']=='#4ADE80',server.annotations
        # Every BookOrbit preset and a custom RGB survives the local editor and storage.
        for name,hex_color in [('orange','#FB923C'),('red','#F87171'),('olive','#84CC16'),('cyan','#22D3EE'),('gray','#9CA3AF')]:
            server.annotations[0]['color']=hex_color
            sync_now(t);wait('import '+name,lambda:notes(tmp)[0]['color']==name)
        server.annotations[0]['color']='#123456'
        sync_now(t);wait('import exact RGB',lambda:notes(tmp)[0]['color']=={'rgb':[18,52,86]})
        t.keys('Space','a','n');t.see('#123456 ✓')
        t.type('Exact RGB comment');t.keys('C-s')
        wait('custom color comment uploaded',lambda:server.annotations[0]['note']=='Exact RGB comment')
        assert server.annotations[0]['color']=='#123456'
        server.annotations[0].update(note='Browser comment',color='#F472B6')
        sync_now(t);wait('browser comment imported',lambda:notes(tmp)[0]['body']=='Browser comment')
        assert notes(tmp)[0]['color']=='pink'
        t.keys('Space','a','a');t.see('Browser comment');t.keys('Escape')
        # Read-only HTTP failure must preserve the local note; edits while disconnected are durable.
        server.offline=True
        path,v=state(tmp);n=notebook(v)['notes'][0];n['body']='Offline edit';n['updated']+=1;path.write_text(json.dumps(v))
        sync_now(t)
        time.sleep(.5)
        t.keys('Space','a','s');t.see('Annotations pending locally');t.keys('Escape')
        assert notes(tmp)[0]['body']=='Offline edit'
        server.offline=False;sync_now(t);wait('offline edit uploaded',lambda:server.annotations[0]['note']=='Offline edit')
        server.annotations.clear();sync_now(t);wait('remote removal imported',lambda:not notes(tmp))
        # Select three letters inside a denominator whose first codepoint uses two UTF-16 units.
        frame = t.see('QWERZ')
        y, line = next((y, row) for y, row in enumerate(frame.splitlines(), 1) if 'QWERZ' in row)
        x = line.index('WERZ') + 1
        t.type(f'\x1b[<0;{x};{y}M\x1b[<32;{x+2};{y}M\x1b[<0;{x+2};{y}m')
        t.see('SELECT')
        t.keys('Space','a','h'); t.see('Highlight'); t.keys('Enter')
        wait('partial MathML operand uploaded',lambda:len(server.annotations)==1)
        annotation = server.annotations[0]
        assert annotation['text']=='WER' and annotation['jumpFileId']==301,annotation
        assert annotation['cfi'].endswith('!/4/6/2/4,/1:3,/1:6)'),annotation
        annotation.update(note='Denominator comment')
        sync_now(t);wait('MathML comment applied',lambda:notes(tmp)[0]['body']=='Denominator comment')
        t.keys('Space','q')
        t.click('EPUB',s.formats(t)); t.see('QWERZ')
        t.keys('Space','a','a'); t.see('Denominator comment'); t.keys('Escape')
        server.annotations.clear();sync_now(t);wait('formula note removal imported',lambda:not notes(tmp))
        # A visible word can span several source nodes with hidden text in between.
        frame = t.see('Lighthouse')
        y, line = next((y, row) for y, row in enumerate(frame.splitlines(), 1) if 'Lighthouse' in row)
        x = line.index('Lighthouse') + 1
        t.type(f'\x1b[<0;{x};{y}M\x1b[<32;{x+9};{y}M\x1b[<0;{x+9};{y}m')
        t.see('SELECT')
        t.keys('Space','a','h'); t.see('Highlight'); t.keys('Enter')
        wait('visible phrase uploaded',lambda:len(server.annotations)==1)
        assert server.annotations[0]['text'] == 'Lighthouse', server.annotations
        server.annotations[0]['note'] = 'Visible quote edited remotely'
        sync_now(t)
        wait('visible quote update imported', lambda: notes(tmp)[0]['body'] == 'Visible quote edited remotely')
        server.annotations.clear();sync_now(t);wait('visible note removal imported',lambda:not notes(tmp))
        t.keys('Space','q');s.formats(t)
        assert any(r[0]=='PATCH' and r[1].startswith(BASE) for r in server.requests)
        server.progress[303]=dict(fileId=303,updatedAt=None,percentage=33,text={"cfi":None,"page":2})
        reads=server.annotation_reads
        t.click('PDF',s.formats(t));t.wait('PDF page opened',lambda f:'2 / 3' in f and 'Space r p' in f)
        wait('PDF annotation sync fetched',lambda:server.annotation_reads>reads)
        time.sleep(.4)
        assert 'BookOrbit annotations synchronized' not in t.run('capture-pane','-p','-t','shelf').stdout
        t.keys('Space','c');t.wait('PDF text ready',lambda f:'NORMAL' in f and 'Loading text' not in f)
        t.keys('v','i','w','Space','a','h');t.see('Highlight');t.keys('3','Enter');t.see('Annotation saved')
        wait('PDF highlight uploaded',lambda:len(server.annotations)==1)
        a=server.annotations[0];assert a['pdf']['page']==1 and a['cfi'] is None and a['text']=='Lighthouse',a
        assert a['pdf']['rect']['width']>0 and a['pdf']['rect']['height']>0
        a['note']='PDF browser comment';sync_now(t)
        def pdf_notes():
            for p in (tmp/'state/botui/positions').glob('*.notes'):
                v=json.loads(p.read_text());ns=notebook(v)['notes']
                if any(n.get('pdf_regions') for n in ns):return ns
            return []
        wait('PDF browser comment imported',lambda:any(n['body']=='PDF browser comment' for n in pdf_notes()))
        t.keys('Space','a','a');t.see('Highlights & notes');t.see('PDF browser comment')
        t.keys('Escape','Escape');t.wait('PDF note list closed',lambda f:'Highlights & notes' not in f and '2 / 3' in f and ('[Esc Read]' in f or 'Space r p' in f))
        t.keys('Space','a','p');t.see('Page note');t.type('My whole-page note');t.keys('Enter')
        wait('local PDF page note saved',lambda:any(n['body']=='My whole-page note' for n in pdf_notes()))
        reads=server.annotation_reads;sync_now(t)
        wait('PDF details refreshed',lambda:server.annotation_reads>reads)
        time.sleep(.4)
        t.keys('Space','a','s');frame=t.see('whole-page PDF notes: 1')
        assert 'In sync: 1 of 2' in frame and 'BookOrbit annotations synchronized' not in frame,frame
        assert 'Go · Local only · My whole-page note' in frame and len(server.annotations)==1,frame
        t.click('My whole-page note', frame)
        t.wait('Follow the local note',lambda f:'BookOrbit annotations' not in f and '2 / 3' in f)
        t.keys('Space','q');s.formats(t)
        print('PASS reader selection → BookOrbit, browser comment/color → reader, offline retry, partial MathML range/reopen, remote delete and PDF geometry/comment round trip')
    finally:t.run('kill-server',required=False)

# Two logins, identical EPUB bytes and file ids, one XDG profile. Opening B must
# not send a local note to B or display an imported note from A.
with tempfile.TemporaryDirectory(prefix='botui-note-accounts-') as name, s.Fixture(False) as server:
    tmp = Path(name)
    server.RequestHandlerClass = Handler
    server.next_id = server.annotation_reads = 0
    server.offline = False
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f'http://127.0.0.1:{server.server_port}/reader'
    accounts = {'alpha': [], 'beta': []}
    for step, user in enumerate(('alpha', 'beta', 'alpha')):
        s.USER = user
        server.annotations = accounts[user]
        reads = server.annotation_reads
        t = s.Terminal(tmp, BINARY, url)
        try:
            s.login(t, url)
            t.keys('Enter')
            t.click('EPUB', s.formats(t))
            frame = t.see('показаны')
            wait('annotations fetched', lambda: server.annotation_reads > reads)
            if step == 0:
                row, line = next((i,l) for i,l in enumerate(frame.splitlines(),1) if 'показаны' in l)
                x = line.index('показаны') + 1
                t.type(f'\x1b[<0;{x};{row}M\x1b[<0;{x};{row}m' * 2)
                t.see('SELECT')
                t.keys('Space','a','n')
                t.see('Note')
                t.type('Private alpha note')
                t.keys('C-s')
                wait('created in alpha', lambda: len(server.annotations) == 1)
                server.annotations.append(dict(server.annotations[0], id=42, note='Imported alpha note'))
            elif step == 1:
                time.sleep(.4)
                assert not accounts['beta'], accounts
                t.keys('Space','a','a')
                time.sleep(.3)
                assert 'alpha note' not in t.run('capture-pane','-p','-t','shelf').stdout
                t.keys('Escape')
            else:
                t.keys('Space','a','a')
                t.see('Private alpha note')
                t.keys('Escape')
            t.keys('Space','q')
            s.formats(t)
            s.quit_shelf(t)
        finally:
            t.run('kill-server',required=False)
    assert not accounts['beta'] and len(accounts['alpha']) == 2, accounts
    print('PASS identical EPUB annotations stay with their BookOrbit login')
