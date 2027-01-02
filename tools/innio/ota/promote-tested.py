"""Create only a Stable index for one explicitly tested, existing OTA package."""
import argparse,hashlib,json,sys,time
from pathlib import Path
sys.path.insert(0,str(Path.cwd()))
from tools.update.package import index_entry,release_index
p=argparse.ArgumentParser()
p.add_argument('release',type=Path)
p.add_argument('output',type=Path)
p.add_argument('--tested-tag',required=True)
p.add_argument('--approved-manifest-sha256',required=True)
p.add_argument('--private',type=Path,required=True)
p.add_argument('--previous',type=Path)
a=p.parse_args()
raw=(a.release/'manifest.json').read_bytes()
if a.tested_tag!=a.release.name or hashlib.sha256(raw).hexdigest()!=a.approved_manifest_sha256:
    raise SystemExit("Approved tag or manifest does not match")
latest=index_entry(a.tested_tag,raw)
old=json.loads(a.previous.read_bytes()) if a.previous else None
if old and (old.get('channel')!='stable' or latest['sequence']<=old['latest']['sequence']):
    raise SystemExit("Expected a newer, tested Stable release")
serial=max(int(time.time()),old['serial']+1 if old else 1)
a.output.mkdir(exist_ok=False)
release_index(a.output,latest,a.private,'innioshelf-beta-01',serial,old.get('withdrawn',[]) if old else [],stable=True)
