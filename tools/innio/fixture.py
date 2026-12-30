import io,zipfile
buf=io.BytesIO()
with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED) as z:
 z.writestr("META-INF/container.xml",'<container><rootfile full-path="OPS/content.opf"/></container>')
 z.writestr("OPS/content.opf",'<package><manifest><item id="b" href="b.xhtml"/><item id="a" href="a.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>')
 z.writestr("OPS/a.xhtml","<html><body><p>First chapter.</p></body></html>")
 z.writestr("OPS/b.xhtml","<html><body><p>Second chapter.</p></body></html>")
epub=buf.getvalue()
from http.server import HTTPServer,BaseHTTPRequestHandler
import ssl,json
class Handler(BaseHTTPRequestHandler):
 def reply(self,data):
  data=data if isinstance(data,bytes) else json.dumps(data).encode()
  self.send_response(200)
  self.send_header('Content-Length',str(len(data)))
  self.end_headers()
  self.wfile.write(data)
 def do_POST(self):
  payload=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
  if self.path.startswith('/api/'):
   assert self.headers['Authorization']=='Bearer demo-access'
   if self.path=='/api/session/local-all':
    sessions=payload['sessions']
    assert payload['deviceInfo']['clientName']=='InnioShelf'
    assert sessions[0]['timeListening']==15 and sessions[0]['currentTime']==550
    self.reply(dict(results=[dict(id=s['id'],success=True) for s in sessions]))
    return
   assert self.path=='/api/me/item/abc/bookmark'
   assert payload==dict(time=11,title="Y2")
   self.server.mark=True
   self.reply(b'OK')
   return
  if self.path=='/login':
   assert payload==dict(username='reader',password='demo-secret') and self.headers['x-return-tokens']=='true'
  else: assert self.path=='/auth/refresh' and self.headers['x-refresh-token']=='demo-refresh'
  self.reply(dict(user=dict(accessToken='demo-access',refreshToken='demo-refresh',bookmarks=([dict(libraryItemId='abc',time=11,title='Y2')] if getattr(self.server,'mark',False) else []),mediaProgress=[dict(libraryItemId='123',currentTime=6.2)])))
 def do_DELETE(self):
  if self.path=='/api/me/item/abc/bookmark/11':
   assert self.headers['Authorization']=='Bearer demo-access'
   self.server.mark=False
   self.reply(b'OK')
   return
  assert self.path=="/api/me/progress/progress123" and self.headers['Authorization']=='Bearer demo-access'
  self.reply(b'OK')
 def do_HEAD(self):
  assert self.headers['Authorization']=='Bearer demo-access'
  if self.path.endswith('/1'):
   self.send_response(200)
   self.send_header('Content-Type','audio/mpeg')
   self.send_header('Content-Length','4')
   self.end_headers()
  else: self.send_error(405)
 def do_GET(self):
  assert self.headers['Authorization']=='Bearer demo-access'
  item=dict(id='123',media=dict(metadata=dict(title='Sample'),audioFiles=[dict(index=i,ino=str(i),duration=5,metadata=dict(size=(2 if i==1 else 20),ext='.mp3')) for i in [1,2]]))
  if self.path.startswith("/api/items/sample/file/"):
   fmt=self.path.rsplit('/',1)[-1]
   data=open('/src/assets/fixtures/book-chapters.'+fmt,'rb').read()
   if fmt=="mp3":data*=200
   start,end=map(int,self.headers["Range"][6:].split("-"))
   piece=data[start:end+1]
   self.send_response(206)
   self.send_header('Content-Length',str(len(piece)))
   self.send_header('Content-Range',f'bytes {start}-{end}/{len(data)}')
   self.end_headers()
   self.wfile.write(piece)
   with open('/tmp/ranges-'+fmt,'a') as w:w.write(str(len(piece))+chr(10))
   return
  if self.path.startswith('/api/items/epub?'): self.reply(dict(media=dict(ebookFile=dict(ino="epubfile"))))
  elif self.path.startswith('/api/items/epub/file/'): self.reply(epub)
  elif self.path.startswith('/api/libraries/') and 'limit=100' in self.path: self.reply(dict(results=[item,dict(id="epub",media=dict(numTracks=0,ebookFormat="epub",metadata=dict(title="Ebook",genres=["Adventure"])))],total=2))
  elif self.path.startswith('/api/me/items-in-progress'): self.reply(dict(libraryItems=[item]))
  elif self.path.startswith('/api/collections'): self.reply(dict(results=[],total=0))
  elif self.path=='/api/libraries': self.reply(dict(libraries=[dict(id=str(i),mediaType='book') for i in range(6)]))
  elif self.path.startswith('/api/libraries/'): self.reply(dict(results=[item]))
  elif self.path.startswith("/api/items/123/file/"):
   if self.headers.get("Range")=="bytes=0-0":
    self.send_response(206)
    self.send_header("Content-Range","bytes 0-0/4")
    self.send_header("Content-Length","1")
    self.end_headers()
    self.wfile.write(b"t")
   else: self.reply(b'test')
  elif self.path.startswith('/api/items/123?'): self.reply(item)
  else: self.send_error(404)
 def do_PATCH(self):
  if self.path=='/api/me/progress/abc':
   assert self.headers['Authorization']=='Bearer demo-access'
   payload=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
   assert payload['progress']==int(payload['isFinished'])
   assert payload['currentTime']==(1800 if payload['isFinished'] else 0)
   self.reply(b'OK')
   return
  assert self.path=='/api/me/progress/123' and self.headers['Authorization']=='Bearer demo-access'
  assert json.loads(self.rfile.read(int(self.headers['Content-Length'])))['currentTime']==7.5
  self.reply(b'OK')
server=HTTPServer(('127.0.0.1',9443),Handler)
ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain('/tmp/local.crt','/tmp/local.key')
server.socket=ctx.wrap_socket(server.socket,server_side=True)
server.serve_forever()
