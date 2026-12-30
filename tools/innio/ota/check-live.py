"""Compare the beta feed served anonymously over HTTPS to the locally verified package."""
import hashlib,json,re,sys
from pathlib import Path
from urllib.parse import urlsplit, urljoin
from urllib.request import build_opener,HTTPRedirectHandler, Request
config=json.loads(Path(sys.argv[1]).read_text())
release=Path(sys.argv[2])
def require(test,why):
    if not test:raise SystemExit(why)
def allowed(url):
    u=urlsplit(url)
    return u.scheme=='https' and u.hostname in config['allowed_redirect_hosts'] and not u.username and not u.password
class Redirects(HTTPRedirectHandler):
    max_redirections=5
    def redirect_request(self,req,fp,code,msg,headers,newurl):
        require(allowed(newurl),'unexpected GitHub redirect host')
        return super().redirect_request(req,fp,code,msg,headers,newurl)
def verify(base,filename,expected):
    url=urljoin(base,filename)
    require(allowed(url),'unexpected channel URL')
    tag=hashlib.sha256()
    size=0
    with build_opener(Redirects()).open(Request(url,headers={'Accept-Encoding':'identity'}),timeout=60) as f:
        require(f.status==200,'unexpected HTTP status')
        while chunk:=f.read(1024*1024):
            size+=len(chunk)
            require(size<=expected.stat().st_size,'file too large')
            tag.update(chunk)
    require(tag.hexdigest()==hashlib.sha256(expected.read_bytes()).hexdigest(),filename+' hash mismatch')
    print('PASS',filename,size,flush=True)
index=json.loads((release/'index/releases.json').read_text())
latest=index['latest']
tag=latest['tag']
require(re.fullmatch('[A-Za-z0-9_-][A-Za-z0-9._-]{0,63}',tag),'invalid tag')
if '--payloads-only' not in sys.argv:
    for f in ['releases.json','releases.sig']:verify(config['index_url'],f,release/'index'/f)
base=config['release_url'].replace('{tag}',tag)
package=release/tag
require(hashlib.sha256((package/'manifest.json').read_bytes()).hexdigest()==latest['manifest_sha256'],'manifest pin')
for f in ['manifest.json','manifest.sig','bootimg.img.gz','rootfs.ext4.gz','recovery.img.gz']:
    verify(base,f,package/f)
