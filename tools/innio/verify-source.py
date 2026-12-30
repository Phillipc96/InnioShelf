"""Compare tracked files against the v13 input hashes without requiring a device."""
from pathlib import Path
from hashlib import sha256
import sys

folder = Path(__file__).resolve().parent
root = folder.parents[1]
entries = (folder / "v13.sha256").read_text().splitlines()
failed = []
for line in entries:
    expected, name = line.split("  ", 1)
    source = (root / name).resolve()
    if not source.is_relative_to(root) or not source.is_file() or sha256(source.read_bytes()).hexdigest() != expected:
        failed.append(name)
if failed or len(entries) != 49:
    sys.exit(f"Unexpected v13 input list or changed files: {failed}")
print(f"{len(entries)} files changed from upstream match the development v13 build.")
