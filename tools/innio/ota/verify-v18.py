"""Exercise the actual Y2Linux update verifier in its regular-file test mode.
Run from the matching Y2Linux tree. Never reads a private key or opens a disk.
"""
import hashlib, json, os, shutil, subprocess, sys, tempfile
from pathlib import Path
here=Path(__file__).resolve().parent
package=Path(sys.argv[1]).resolve()
candidate=Path(sys.argv[2]).resolve()
listing=Path(sys.argv[3]).resolve()
def read(p):return json.loads(p.read_bytes())
def check(ok,why):
    if not ok: raise ValueError(why)
m=read(package/'manifest.json')
versions=read(candidate/'metadata/versions.json')
check(m['sequence']==versions['update_sequence'] and m['release_version']==versions['release_version'],'version mismatch')
check(m['allow_downgrade'] is False and m['rollback_allowed'] is True,'release policy')
check(m['key_id']=='innioshelf-beta-01','signer')
check(set(m['payloads'])=={'rootfs','bootimg','recovery'},'payload list')
with tempfile.TemporaryDirectory() as temp:
    root=Path(temp)
    conf=root/'etc/y2linux'
    base=root/'data/updates'
    conf.mkdir(parents=True)
    base.mkdir(parents=True, mode=0o700)
    (root/'run/y2').mkdir(parents=True)
    (root/'data/.y2data-schema').write_text('1')
    for part in ['channel','trust','compat']:
        data=subprocess.check_output(['debugfs','-R',f'cat /etc/y2linux/update-{part}.json',str(candidate/'Y2ROOT.img')],stderr=subprocess.DEVNULL)
        if part!='compat':
            check(json.loads(data)==read(Path('tools/update')/(part+'.json')),part)
        (conf/f'update-{part}.json').write_bytes(data)
    compat=read(conf/'update-compat.json')
    check(compat['sequence']==m['sequence'],'wrong installation floor')
    shutil.copytree(package,base/'pending')
    (base/'idx').mkdir(mode=0o700)
    for n in ('releases.json','releases.sig'):shutil.copyfile(listing/n,base/'idx'/n)
    subprocess.run(['cc','-O2','-Wall','-Wextra','-Werror','-DY2_UPDATE_TEST','-pthread','tools/update/core.c','-lsodium','-ljson-c','-lz','-o',str(root/'check')],check=True)
    def core(cmd,folder,stale=False):
        r=subprocess.run([str(root/'check'),cmd,'/data/updates/'+folder],capture_output=True,env=dict(os.environ,Y2_TEST_ROOT=temp))
        if stale:
            check(r.returncode==1 and json.loads(r.stdout).get('failure')=='downgrade/replay refused','same version was not refused: '+str(r.stdout[:250]))
            return
        check(r.returncode==0,str(r.stderr[:300])+str(r.stdout[:300]))
        return json.loads(r.stdout)
    index=core('check-index','idx')
    check(index['latest']['manifest_sha256']==hashlib.sha256((package/'manifest.json').read_bytes()).hexdigest(),'index mismatch')
    check(index['latest']['sequence']==m['sequence'],'wrong index sequence')
    core('check-manifest','pending',True)
    print('PASS installed channel, public key, signed index, manifest pin and same-version refusal',flush=True)
    oldcore=root/'original.c'
    oldcore.write_bytes(subprocess.check_output(['git','show','4352da9f0f7d82dea69fbd77eb232ab0009c8c91:tools/update/core.c']))
    subprocess.run(['cc','-O2','-Wall','-Wextra','-Werror','-DY2_UPDATE_TEST','-pthread','-Itools/update',str(oldcore),'-lsodium','-ljson-c','-lz','-o',str(root/'check')],check=True)
    for part in ['channel','trust','compat']:
        data=subprocess.check_output(['debugfs','-R',f'cat /etc/y2linux/update-{part}.json','out/Y2-InnioShelf-v17/Y2ROOT.img'],stderr=subprocess.DEVNULL)
        if part!='compat':check(json.loads(data)==read(conf/f'update-{part}.json'),part)
        else:check(json.loads(data)['sequence']==22803,'v17 floor')
        (conf/f'update-{part}.json').write_bytes(data)
    check(core('check-index','idx')==index,'v17 index')
    checked=core('check','pending')
    check(checked['_manifest_sha256']==index['latest']['manifest_sha256'],'unexpected manifest')
    print('PASS v17 configuration accepts signed v18 and all payloads')
