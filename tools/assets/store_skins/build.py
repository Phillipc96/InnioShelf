#!/usr/bin/env python3
"""Build Reborn's own skins for the store: store-skins/<id>/.

  fonts.sh FOLDER                 fetch their fonts once
  build.py FOLDER [ID …]          write every skin, or the ones named

Needs Pillow and fontTools. After it: tools/skins/skins.py check store-skins/<id>, then publish.
"""
import importlib
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
SKINS = ("platter", "departures", "comic", "full_bleed", "night_garden", "tuner", "grotesk", "orbit", "blueprint",
         "gazette")


def main():
    fonts, wanted = Path(sys.argv[1]), sys.argv[2:] or SKINS
    for name in wanted:
        module = importlib.import_module(name.replace("-", "_"))
        skin = module.build(fonts) if getattr(module, "DRAWS_LETTERS", False) else module.build()
        skin.write(fonts)
        print(skin.id)


if __name__ == "__main__":
    main()
