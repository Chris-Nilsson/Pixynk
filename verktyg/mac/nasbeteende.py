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
