"""Samlar licenstexterna för alla Rust-bibliotek som ingår i Pixynk.exe.

Användning: python verktyg/licenser.py <utfil> [--offline]

Bara bibliotek som följer med programmet räknas, inte de som bara används
när det byggs eller provas. Texterna tas ur bibliotekens egna paket.
"""

import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
# Texter för paket som saknar dem, hämtade ur bibliotekens källkod.
EXTRA = pathlib.Path(__file__).parent / "licenstexter"
NAMN = ("license", "licence", "copying", "notice", "unlicense", "copyright")


def main() -> int:
    ut = pathlib.Path(sys.argv[1])
    argument = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET]
    if "--offline" in sys.argv:
        argument.append("--offline")
    data = json.loads(subprocess.run(argument, check=True, capture_output=True, text=True, encoding="utf-8").stdout)
    noder = {nod["id"]: nod for nod in data["resolve"]["nodes"]}
    paket = {p["id"]: p for p in data["packages"]}
    rot = next(p["id"] for p in data["packages"] if p["name"] == "pixynk")
    sedda, kvar = set(), [rot]
    while kvar:
        id = kvar.pop()
        if id in sedda:
            continue
        sedda.add(id)
        for dep in noder[id]["deps"]:
            # Bara vanliga beroenden, inte för bygge eller prov.
            if any(slag["kind"] is None for slag in dep["dep_kinds"]):
                kvar.append(dep["pkg"])
    bibliotek = sorted(
        (paket[id] for id in sedda if paket[id]["source"]),
        key=lambda p: (p["name"], p["version"]),
    )
    delar = [
        "Rust-bibliotek i Pixynk / Rust libraries in Pixynk\n",
        f"{len(bibliotek)} bibliotek. Licensen står vid varje bibliotek, följd av texterna ur dess paket.\n",
    ]
    saknas = []
    for p in bibliotek:
        mapp = pathlib.Path(p["manifest_path"]).parent
        filer = sorted(
            f for f in mapp.iterdir() if f.is_file() and f.name.lower().startswith(NAMN)
        )
        delar.append("=" * 78)
        delar.append(f"{p['name']} {p['version']}")
        delar.append(f"Licens / License: {p.get('license') or '?'}")
        if p.get("repository"):
            delar.append(f"Källkod / Source: {p['repository']}")
        if not filer and (EXTRA / f"{p['name']}.txt").is_file():
            filer = [EXTRA / f"{p['name']}.txt"]
        if not filer:
            saknas.append(f"{p['name']} {p['version']}")
            delar.append("(Paketet innehåller ingen licenstext / The package contains no license text)")
        for fil in filer:
            delar.append("-" * 78)
            delar.append(fil.name)
            delar.append(fil.read_text(encoding="utf-8", errors="replace").strip())
        delar.append("")
    ut.parent.mkdir(parents=True, exist_ok=True)
    ut.write_text("\n".join(delar) + "\n", encoding="utf-8")
    print(f"{len(bibliotek)} bibliotek")
    if saknas:
        print(f"Licenstext saknas för: {', '.join(saknas)}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
