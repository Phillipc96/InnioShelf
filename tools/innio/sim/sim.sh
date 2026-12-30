set -eu
mkdir -p /test /media/internal/music /media/sd
cd /test
cp -R /src/app /src/crates /src/.cargo /src/Cargo.* /src/rust-toolchain.toml .
for x in vendor tools skins assets FFMPEG_VERSION tests docs; do ln -s "/src/$x" "$x"; done
python3 - <<'PY'
from pathlib import Path
f=Path('app/reborn/src/audiobookshelf/volumes.rs')
s=f.read_text()
s=s[:s.index('    let src = storage::sources')] + '''    if write && !Path::new("/tmp/open").exists(){return None;} fs::read_to_string("/tmp/card-id").ok().filter(|s|!s.is_empty())
}
''' + s[s.index('pub(super) fn writable'):]+Path('/sim/sim.rs').read_text()
f.write_text(s)
p=f.with_name("window.rs")
p.write_text(p.read_text().replace("use reborn_platform::client::sd_write_window;", """
fn sd_write_window(open:bool)->std::result::Result<(),String>{
 if open {
    if Path::new("/tmp/deny").exists(){return Err("denied".into());}
    let mut file=fs::OpenOptions::new().create(true).append(true).open("/tmp/open").unwrap();
    file.write_all(b"x").unwrap();
 }else{fs::remove_file("/tmp/open").unwrap();}
 Ok(())
}
"""))
p=Path('app/reborn/src/main_loop.rs')
s=p.read_text()
key='    while !reborn_platform::stop_requested() {'
assert s.count(key)==1
p.write_text(s.replace(key,'''    if std::env::var_os("SIMULATE_CARD").is_some(){
        std::panic::set_hook(Box::new(|info|{eprintln!("FAIL {info}");std::process::exit(1);}));
        rt.exercise_v13(); std::process::exit(0);
    }
'''+key))
PY
cargo build --locked --offline -p reborn --bin reborn
SIMULATE_CARD=1 /tmp/check/debug/reborn --headless --data-dir /tmp/state --socket /tmp/ctrl.sock --music-dir /media/internal/music --fixtures /src/assets/fixtures
