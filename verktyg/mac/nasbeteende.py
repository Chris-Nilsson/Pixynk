"""Hur en nätverksmapp på Mac beter sig direkt efter en ändring. Körs bara hos
GitHub, mot Sambadelningen från provdiskar.sh. Skriver vad som syns, rättar inget."""
import os, sys, time, unicodedata, shutil

ROT = os.path.join(os.environ["BILDSYNK_DELNING"], "beteende")
NFC = lambda s: unicodedata.normalize("NFC", s)
NFD = lambda s: unicodedata.normalize("NFD", s)
fel = {}

def notera(prov, ok):
    fel.setdefault(prov, [0, 0])[0 if ok else 1] += 1

shutil.rmtree(ROT, ignore_errors=True)
os.mkdir(ROT)
for nr in range(20):
    bas = os.path.join(ROT, str(nr))
    # 1. Mappar med å, ä och ö skapas som os.makedirs gör, och letas upp direkt.
    inne = os.path.join(bas, NFC("Källa"), NFC("Öland"))
    os.makedirs(inne)
    for namn, form in (("NFC", NFC), ("NFD", NFD)):
        sok = os.path.join(bas, form("Källa"))
        notera("1 stat " + namn, os.path.isdir(sok))
        notera("1 realpath " + namn, os.path.isdir(os.path.realpath(sok)))
    verklig = os.path.realpath(os.path.join(bas, NFC("Källa")))
    notera("1 realpath ger NFC", verklig == NFC(verklig))
    # 2. Tom fil tas, en annan flyttas över den, och platsen läses direkt.
    fran, till = os.path.join(bas, "a.jpg"), os.path.join(inne, "a.jpg")
    with open(fran, "wb") as f:
        f.write(b"innehall")
    fore = os.lstat(fran)
    os.close(os.open(till, os.O_CREAT | os.O_EXCL | os.O_WRONLY))
    os.lstat(till)
    os.rename(fran, till)
    efter = os.lstat(till)
    notera("2 storlek direkt", efter.st_size == 8)
    notera("2 tid direkt = före", efter.st_mtime_ns == fore.st_mtime_ns)
    fd = os.open(till, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    oppnad = os.fstat(fd)
    os.close(fd)
    notera("2 storlek efter open", oppnad.st_size == 8)
    notera("2 tid efter open = före", oppnad.st_mtime_ns == fore.st_mtime_ns)
    notera("2 lstat efter open = open", os.lstat(till).st_mtime_ns == oppnad.st_mtime_ns)
    notera("2 källan borta", not os.path.lexists(fran))
    # 3. En mapp listas, en fil flyttas dit, och mappen listas igen.
    korg = os.path.join(bas, "korg")
    os.mkdir(korg)
    os.listdir(korg)
    os.rename(till, os.path.join(korg, "a.jpg"))
    notera("3 listan direkt", os.listdir(korg) == ["a.jpg"])
    time.sleep(0.2)
    notera("3 listan efter 0,2 s", os.listdir(korg) == ["a.jpg"])
    # 4. En nyskriven fils tid, direkt och en stund senare.
    ny = os.path.join(bas, "ny.jpg")
    with open(ny, "wb") as f:
        f.write(b"x" * 1000)
    t0 = os.lstat(ny).st_mtime_ns
    time.sleep(1.5)
    notera("4 tiden står still", os.lstat(ny).st_mtime_ns == t0)
    os.utime(ny, ns=(t0, 1262779200 * 10**9))
    notera("4 satt tid syns direkt", os.lstat(ny).st_mtime_ns == 1262779200 * 10**9)

print(f"macOS {os.uname().release}, {sys.argv[1] if len(sys.argv) > 1 else ''}")
for prov, (ja, nej) in sorted(fel.items()):
    print(f"{prov:28} ja {ja:2}  nej {nej:2}")
shutil.rmtree(ROT, ignore_errors=True)

# 5. Som testerna: fyra trådar skapar, läser och tar bort egna mappar samtidigt.
import threading
def tradar(namn_mal):
    utfall = [0, 0]
    def arbeta(t):
        for nr in range(15):
            bas = os.path.join(ROT2, f"{t}-{nr}")
            mal = os.path.join(bas, namn_mal)
            os.makedirs(os.path.join(mal, "m"))
            with open(os.path.join(mal, "m", "a.jpg"), "wb") as f:
                f.write(b"a")
            try:
                ok = os.path.isdir(os.path.realpath(mal)) and os.listdir(os.path.join(mal, "m")) == ["a.jpg"]
            except OSError:
                ok = False
            utfall[0 if ok else 1] += 1
            shutil.rmtree(bas, ignore_errors=True)
    tr = [threading.Thread(target=arbeta, args=(t,)) for t in range(4)]
    [t.start() for t in tr]
    [t.join() for t in tr]
    print(f"5 fyra trådar, {namn_mal!r:8}      ja {utfall[0]:2}  nej {utfall[1]:2}")
ROT2 = os.path.join(os.environ["BILDSYNK_DELNING"], "beteende2")
os.makedirs(ROT2, exist_ok=True)
tradar("Mal")
tradar(NFC("Mål"))
shutil.rmtree(ROT2, ignore_errors=True)

# 6. Filnummer och systemets egen realpath för samma mapp i båda formerna.
import ctypes
libc = ctypes.CDLL(None)
libc.realpath.restype = ctypes.c_char_p
def verklig(p):
    buf = ctypes.create_string_buffer(4096)
    r = libc.realpath(p.encode(), buf)
    return r.decode() if r else f"FEL {ctypes.get_errno()}"
ROT3 = os.path.join(os.environ["BILDSYNK_DELNING"], "beteende3")
for form, namn in (("NFC", NFC("Mål")), ("NFD", NFD("Mål"))):
    bas = os.path.join(ROT3, form)
    os.makedirs(os.path.join(bas, namn, "m"))
    nfc_ino = os.stat(os.path.join(bas, NFC("Mål"))).st_ino
    nfd_ino = os.stat(os.path.join(bas, NFD("Mål"))).st_ino
    r = verklig(os.path.join(bas, NFC("Mål")))
    rform = "NFC" if r == NFC(r) else ("NFD" if r == NFD(r) else "blandad")
    r_ino = os.stat(r).st_ino if not r.startswith("FEL") else -1
    rn = verklig(os.path.join(bas, NFC("Mål"), "m"))
    time.sleep(1)
    senare = os.stat(os.path.join(bas, NFC("Mål"))).st_ino
    print(f"6 skapad {form}: ino NFC=NFD {nfc_ino == nfd_ino}, realpath {rform} {r[-8:]!r},"
          f" ino realpath=NFC {r_ino == nfc_ino}, undermapp {verklig(rn)[-6:]!r}, ino efter 1 s samma {senare == nfc_ino}")
    print(f"  listning: {[ (n, n == NFC(n)) for n in os.listdir(bas)]}")
shutil.rmtree(ROT3, ignore_errors=True)

# 7. Exakt som testerna i Rust: create_dir_all börjar med den innersta mappen,
# filen skrivs och får en satt tid, sedan letas allt upp med hela tecken.
def rust_skapa(p):
    try:
        os.mkdir(p)
    except FileNotFoundError:
        rust_skapa(os.path.dirname(p))
        os.mkdir(p)
ROT4 = os.path.join(os.environ["BILDSYNK_DELNING"], "beteende4")
os.makedirs(ROT4, exist_ok=True)
for variant in ("innerst först", "uppifrån"):
    utfall = {}
    for nr in range(20):
        bas = os.path.join(ROT4, f"{variant[0]}{nr}")
        os.mkdir(bas)
        mapp = os.path.join(bas, NFC("Källa"), "2025")
        if variant == "innerst först":
            rust_skapa(mapp)
        else:
            os.makedirs(mapp)
        fil = os.path.join(mapp, NFC("bara här.jpg"))
        with open(fil, "wb") as f:
            f.write(b"bara")
        fd = os.open(fil, os.O_WRONLY)
        os.utime(fd, ns=(10**18, 1262779200 * 10**9))
        os.close(fd)
        for namn, prov in (
            ("lstat Källa", lambda: os.lstat(os.path.join(bas, NFC("Källa")))),
            ("lstat filen", lambda: os.lstat(fil)),
            ("realpath Källa", lambda: verklig(os.path.join(bas, NFC("Källa"))).startswith("/") or 1/0),
            ("listdir Källa", lambda: os.listdir(os.path.join(bas, NFC("Källa")))),
        ):
            try:
                prov()
                ok = True
            except Exception:
                ok = False
            utfall.setdefault(namn, [0, 0])[0 if ok else 1] += 1
    for namn, (ja, nej) in utfall.items():
        print(f"7 {variant:14} {namn:15} ja {ja:2}  nej {nej:2}")
shutil.rmtree(ROT4, ignore_errors=True)
