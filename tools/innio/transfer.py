"""Local-only fixture: first response is interrupted. Require a resumed request."""
from http.server import HTTPServer, BaseHTTPRequestHandler
import ssl,socket,threading,time
def stall():
    with socket.create_server(("127.0.0.1",9445)) as server:
        while True:
            sock,_=server.accept()
            with sock:
                time.sleep(4)
threading.Thread(target=stall,daemon=True).start()
class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        self.do_GET()
    def do_GET(self):
        if self.path=='/health':
            self.send_response(200)
            self.send_header('Content-Length','2')
            self.end_headers()
            self.wfile.write(b'ok')
            return
        if self.path!='/api/items/range/file/sample' or self.headers['Authorization']!='Bearer dummy' or self.headers['Host']!='localhost:9446':
            self.send_error(404)
            return
        size=320*1024
        data=bytes(i%251 for i in range(size))
        if self.server.first:
            self.server.first=False
            self.send_response(200)
            self.send_header('Content-Length',str(size))
            self.end_headers()
            self.wfile.write(data[:128*1024])
            self.close_connection=True
            return
        start=112*1024
        if self.headers.get('Range')!=f'bytes={start}-{size-1}':
            self.send_error(416)
            return
        self.send_response(206)
        self.send_header('Content-Length',str(size-start))
        self.send_header('Content-Range',f'bytes {start}-{size-1}/{size}')
        self.end_headers()
        self.wfile.write(data[start:])
server=HTTPServer(('127.0.0.1',9444),Handler)
server.first=True
ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain('/tmp/local.crt','/tmp/local.key')
server.socket=ctx.wrap_socket(server.socket,server_side=True)
server.serve_forever()
