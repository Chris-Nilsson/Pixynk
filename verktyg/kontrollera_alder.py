"""Stoppar bygget om ett bibliotek i Cargo.lock är yngre än 14 dagar.

Kontrollerar också att varje bibliotek kommer från crates.io och att
kontrollsumman i Cargo.lock är den som crates.io anger.
"""

import json
import sys
import tomllib
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone

MINSTA_ALDER = timedelta(days=14)
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"

# (namn, version): varför den får vara yngre, till exempel ett rättat säkerhetshål.
UNDANTAG: dict[tuple[str, str], str] = {}


def indexadress(namn: str) -> str:
    n = namn.lower()
    if len(n) <= 2:
        mapp = str(len(n))
    elif len(n) == 3:
        mapp = f"3/{n[0]}"
    else:
        mapp = f"{n[:2]}/{n[2:4]}"
    return f"https://index.crates.io/{mapp}/{n}"


def granska(paket: dict) -> str | None:
    namn, version = paket["name"], paket["version"]
    if paket.get("source") is None:
        return None  # vår egen kod
    if paket["source"] != CRATES_IO:
        return f"{namn} {version}: kommer inte från crates.io"
    with urllib.request.urlopen(indexadress(namn), timeout=30) as svar:
        rader = [json.loads(rad) for rad in svar.read().splitlines()]
    post = next((r for r in rader if r["vers"] == version), None)
    if post is None:
        return f"{namn} {version}: finns inte på crates.io"
    if post["cksum"] != paket.get("checksum"):
        return f"{namn} {version}: fel kontrollsumma"
    if post["yanked"]:
        return f"{namn} {version}: återkallad"
    if (namn, version) in UNDANTAG:
        return None
    if "pubtime" not in post:
        return f"{namn} {version}: publiceringsdatum saknas"
    alder = datetime.now(timezone.utc) - datetime.fromisoformat(post["pubtime"])
    if alder < MINSTA_ALDER:
        return f"{namn} {version}: bara {alder.days} dagar gammal"
    return None


def main() -> int:
    with open("Cargo.lock", "rb") as fil:
        paket = tomllib.load(fil)["package"]
    with ThreadPoolExecutor(16) as trad:
        fel = [f for f in trad.map(granska, paket) if f]
    for rad in fel:
        print(rad)
    print(f"{len(paket)} paket kontrollerade, {len(fel)} fel")
    return 1 if fel else 0


if __name__ == "__main__":
    sys.exit(main())
