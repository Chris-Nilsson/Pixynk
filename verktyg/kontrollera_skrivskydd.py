"""Stoppar bygget om någon fil stänger av skrivskyddet i clippy.toml.

Bara filerna i UNDANTAG får stänga av spärrar, och bara de som står där.
"""

import re
import sys
from collections import Counter
from pathlib import Path

UNDANTAG: dict[str, set[str]] = {
    # Anropen till Windows. Granskas dessutom mot FORBJUDET nedan.
    "crates/karna/src/system.rs": {"unsafe_code"},
    # Avkodar bilder och film. Granskas dessutom mot BARA_AVKODA nedan.
    "crates/karna/src/avkodning.rs": {"unsafe_code"},
    # Motsvarigheterna för macOS. Granskas dessutom mot MAC_TILLATET nedan.
    "crates/karna/src/system_mac.rs": {"unsafe_code"},
    "crates/karna/src/avkodning_mac.rs": {"unsafe_code"},
    # Startar ExifTool. Granskas dessutom mot BARA_STARTA nedan.
    "crates/karna/src/exiftool.rs": {"disallowed_methods"},
    # Sparar profiler i appens egen mapp och vägrar mappar som jämförs.
    "crates/tjanst/src/lager.rs": {"disallowed_methods"},
    # Startar rclone. Granskas dessutom mot BARA_KOPIERA nedan. Delen som
    # jämför får aldrig bero på kopieringen, se BARA_LASA nedan.
    "crates/kopiera/src/rclone.rs": {"disallowed_methods"},
    # Skriver kopieringens logg, bara som nya filer utanför jämförda mappar.
    "crates/kopiera/src/logg.rs": {"disallowed_methods"},
    # Flyttar filer inom samma disk. Granskas dessutom mot BARA_FLYTTA nedan.
    "crates/kopiera/src/flytta.rs": {"disallowed_methods", "unsafe_code"},
    # Samma flytt på Mac. Hela filen vaktas av MAC_FLYTTEN nedan.
    "crates/kopiera/src/flytta_mac.rs": {"disallowed_methods", "unsafe_code"},
    # Raderar filer i papperskorgen. Granskas dessutom mot BARA_RADERA nedan.
    "crates/kopiera/src/radera.rs": {"disallowed_methods"},
    # Papperskorgens egna filer. Granskas dessutom mot BARA_MARKA nedan.
    "crates/kopiera/src/korgfiler.rs": {"disallowed_methods", "unsafe_code"},
    # Testerna för papperskorgen, med påhittade filer.
    "crates/kopiera/src/prov_papperskorg.rs": {"disallowed_methods"},
    "crates/kopiera/src/prov_mappar.rs": {"disallowed_methods"},
    # Lägger in schemat i Windows. Granskas dessutom mot BARA_SCHEMA nedan.
    "src-tauri/src/uppgift.rs": {"disallowed_methods"},
    # Visar notiser. Granskas dessutom mot BARA_NOTIS nedan.
    "src-tauri/src/notis.rs": {"unsafe_code"},
    # Skapar testmappar och används bara av testerna.
    "crates/testdata/src/lib.rs": {"disallowed_methods"},
}

SPARRAR = (
    "disallowed_methods",
    "disallowed_types",
    "unsafe_code",
    "clippy::all",
    "clippy::style",
    "warnings",
)
AVSTANGT = re.compile(r"\b(?:allow|warn|expect)\s*\(([^)]*)\)")

# Windowsfunktioner som kan ändra filer får inte nämnas i kärnan alls.
FORBJUDET = re.compile(
    r"\b(?:WriteFile|DeleteFile|RemoveDirectory|CreateDirectory|MoveFile|CopyFile"
    r"|ReplaceFile|SetFile|SetEndOfFile|CreateHardLink|CreateSymbolicLink"
    r"|DeviceIoControl|GENERIC_WRITE|GENERIC_ALL|FILE_WRITE|FILE_GENERIC_WRITE"
    r"|FILE_FLAG_DELETE_ON_CLOSE|CREATE_ALWAYS|CREATE_NEW|OPEN_ALWAYS"
    r"|TRUNCATE_EXISTING)\w*"
)


# exiftool.rs får starta programmet men inget annat: inga filer öppnas där, och
# ExifTool får bara de fasta argumenten.
STARTAR = "crates/karna/src/exiftool.rs"
BARA_STARTA = re.compile(
    r"\bfs\b|\bFile\b|\bOpenOptions\b|\.arg\(|\.raw_arg\(|\.args\((?!(?:argument|skript)\))"
    r"|-overwrite_original|-tagsFromFile|-(?:o|w|execute|stay_open|@)\b|\"-[^\"]*="
)

# Filerna för macOS får bara använda det som står här. Allt annat stoppas, så
# att inget som kan skriva, flytta eller radera kommer in obemärkt.
MAC_TILLATET: dict[str, set[str]] = {
    "crates/karna/src/system_mac.rs": set(
        # Fel, tal och strukturer.
        "ENOTSUP EINVAL ENOTTY PATH_MAX _SC_PAGESIZE sysconf time_t tm localtime_r"
        # Läser om en disk och dess filer.
        " statfs getfsstat MNT_NOWAIT MNT_DONTBROWSE MNT_LOCAL attrlist getattrlist"
        " ATTR_BIT_MAP_COUNT ATTR_VOL_INFO ATTR_VOL_UUID fcntl F_NOCACHE F_GETPATH"
        # Släpper en fil ur minnet. Ytan går bara att läsa.
        " mmap munmap msync mincore PROT_READ MAP_SHARED MAP_FAILED MS_SYNC MS_INVALIDATE"
        # Sparar det som redan är skrivet.
        " fsync"
        # Text, kontrollsumma och vila.
        " CFRelease CFStringCreateWithBytes CFStringCreateMutableCopy CFStringNormalize"
        " CFStringGetLength CFStringGetCharacters CFLocaleCopyPreferredLanguages"
        " CFArrayGetCount CFArrayGetValueAtIndex CC_SHA256_Init CC_SHA256_Update"
        " CC_SHA256_Final IOPMAssertionCreateWithName IOPMAssertionRelease"
        # Visar en fil i Finder.
        " NSArray NSWorkspace NSURL arrayWithObject sharedWorkspace"
        " activateFileViewerSelectingURLs fileURLWithFileSystemRepresentation"
        " isDirectory relativeToURL".split()
    ),
    "crates/karna/src/avkodning_mac.rs": set(
        "CGDataProviderCreateDirect CGColorSpaceCreateWithName CGBitmapContextCreate"
        " CGContextSetInterpolationQuality CGContextSetRGBFillColor CGContextFillRect"
        " CGContextDrawImage CGImageGetWidth CGImageGetHeight"
        " CGImageSourceCreateWithDataProvider CGImageSourceGetPrimaryImageIndex"
        " CGImageSourceCreateImageAtIndex CGImageSourceCopyPropertiesAtIndex"
        " CFDictionaryGetValue CFNumberGetValue AVURLAsset URLAssetWithURL options"
        " AVAssetImageGenerator assetImageGeneratorWithAsset duration"
        " setAppliesPreferredTrackTransform copyCGImageAtTime actualTime error".split()
    ),
}
MAC_NAMN = (
    re.compile(r"\blibc::(\w+)"),
    re.compile(r"\bclass!\((\w+)\)"),
    re.compile(r'\bklass\(c"(\w+)"\)'),
)
# Funktionerna i macOS som filen själv beskriver.
MAC_EXTERN = re.compile(r'\bextern "C" \{\n(.*?)\n\}', re.S)
MAC_ANROP = re.compile(r"\bmsg_send!\s*\[(.*?)\](?=[;,)\s])", re.S)
MAC_METOD = re.compile(r",\s*(\w+)\s*(?=:(?!:)|\Z)")
MAC_ALDRIG = re.compile(
    r"\bfs::(?!MetadataExt\b|FileExt;|\{File, Metadata\}|File;)\w*|\bFile::(?!open\b)\w+"
    r"|\bOpenOptions\b|\bCommand\b|\bwrite_(?:at|all)\w*|\buse libc\b|\bsel!|\bdlsym\b"
    r"|\blink_name\b"
)

# avkodning.rs får bara läsa: inget där får kunna skriva en bild, en film eller
# en ström, öppna något med en adress eller hämta kod utanför Windows egen mapp.
AVKODAR = "crates/karna/src/avkodning.rs"
BARA_AVKODA = re.compile(
    r"\bfs::(?!File\b|FileExt\b)|File::|\bOpenOptions\b|seek_write|write_all|Encoder|SinkWriter"
    r"|STGM_\w+|SHCreateStream\w*|FromFilename|FromURL|ObjectFromURL|MFCreateFile"
    r"|LoadLibrary(?!ExW)\w*|LoadLibraryExW\([^;]*?None, (?!LOAD_LIBRARY_SEARCH_SYSTEM32)"
    r"|\.Write\("
)

# rclone.rs får bara köra `rclone copy` med de fasta argumenten, och alltid
# spara undan det som ersätts.
KOPIERAR = "crates/kopiera/src/rclone.rs"
BARA_KOPIERA = re.compile(
    r"\bfs::(?!File::open\b)|\bOpenOptions\b|\.raw_arg\("
    r"|\.args\((?!FASTA\))|\.arg\((?!\"copy\"\)|\"--backup-dir\"\)|\"--dry-run\"\)"
    r"|&jobb\.(?:fran|till|undan)\))"
)
RCLONE_FASTA = {
    "--files-from-raw",
    "-",
    "--ignore-times",
    "--config=",
    "--use-json-log",
    "--log-level=INFO",
    "--stats=500ms",
    "--retries=1",
    "--transfers=1",
    "--no-update-dir-modtime",
    "--local-no-clone",
    # Ändrar bara hur namn med å, ä och ö läses.
    "--local-unicode-normalization",
}
# Paketen som jämför läser bara och får inte bero på kopieringen. I fönstrets
# paket får bara de här filerna nämna den.
BARA_LASA = ("crates/karna", "crates/tjanst")
FAR_KOPIERA = {"src-tauri/src/kopiering.rs"}
KOPIERINGEN = re.compile(r"\bkopiera::|\buse kopiera\b|\bextern crate\b")
# Loggen får bara skapa nya filer.
LOGGAR = "crates/kopiera/src/logg.rs"
BARA_LOGGA = re.compile(
    r"\bfs::(?!\{self, File\}|create_dir_all\b)\w*|File::(?!create_new\b)\w+|\bOpenOptions\b"
    r"|\bCommand\b"
)
# flytta.rs får bara skapa mappar och göra en flytt som varken skriver över
# eller går till en annan disk: MoveFileExW med noll som sista argument.
FLYTTAR = "crates/kopiera/src/flytta.rs"
FLYTTEN = "MoveFileExW(fran.as_ptr(), till.as_ptr(), 0)"
BARA_FLYTTA = re.compile(
    r"\bfs::(?!create_dir\()\w*|\bFile\b|\bOpenOptions\b|\bDirBuilder\b|\bCommand\b|MOVEFILE_"
)
# flytta_mac.rs får bara flytta med RENAME_EXCL, eller till en plats som den
# själv nyss har tagit med en tom fil. Bara den tomma filen får tas bort.
FLYTTAR_MAC = "crates/kopiera/src/flytta_mac.rs"
MAC_FLYTTEN = (
    "libc::renamex_np(fran.as_ptr(), till.as_ptr(), libc::RENAME_EXCL)",
    """    drop(File::create_new(till)?);
    // Någon kan ha hunnit skriva i den tomma filen. Då är den inte vår längre.
    if !ar_tom(till) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let svar = fs::rename(fran, till);
""",
    """    if svar.is_err() && fran.symlink_metadata().is_ok() && ar_tom(till) {
        let _ = fs::remove_file(till);
    }
""",
    """    plats
        .symlink_metadata()
        .is_ok_and(|info| info.is_file() && info.len() == 0)
""",
)
MAC_FLYTTENS_ANROP = {
    "libc::ENOTSUP": 1, "libc::EINVAL": 1, "libc::renamex_np": 1, "libc::RENAME_EXCL": 1,
    "File::create_new": 1, "fs::rename": 1, "fs::remove_file": 1, "fs::{self, File}": 1,
}
# radera.rs får bara ta bort en fil i taget i en papperskorg, och tomma mappar.
RADERAR = "crates/kopiera/src/radera.rs"
BARA_RADERA = re.compile(
    r"\bfs::(?!remove_file\(korg\.plats\(sokvag\)\)|remove_dir\(korg\.plats\(mapp\)\))\w*"
    r"|\bFile\b|\bOpenOptions\b|\bCommand\b"
)
# korgfiler.rs får bara skapa nya filer och sätta attribut på dem.
MARKER = "crates/kopiera/src/korgfiler.rs"
BARA_MARKA = re.compile(
    r"\bfs::(?!File;)\w*|\bFile::(?!create_new\b|open\b)\w+|\bOpenOptions\b|\bCommand\b"
)
# lager.rs får bara ändra i appens egen mapp: ta bort sin egen tillfälliga fil
# och byta ut listan över tillåtna mappar.
LAGRAR = "crates/tjanst/src/lager.rs"
BARA_LAGRA = re.compile(
    r"\bfs::(?!\{self, File\}|metadata\b|read\(|create_dir_all\(&self\.mapp\)"
    r"|remove_file\(self\.plats\)|rename\(&ny, &plats\)|TryLockError;|OpenOptionsExt::share_mode\(&mut val, 0\))\w*|\bCommand\b"
)
# uppgift.rs får bara starta schtasks.exe, för att visa, skapa och ta bort en
# uppgift som körs utan administratör och aldrig väcker datorn.
SCHEMA = "src-tauri/src/uppgift.rs"
BARA_SCHEMA = re.compile(r'\bfs::|\bFile\b|\bOpenOptions\b|\.arg\(|\.raw_arg\(|"/(?!Query"|Create"|Delete"|TN"|XML"|F")')
SCHEMAKRAV = (
    r'.join(r"System32\schtasks.exe")',
    "<LogonType>InteractiveToken</LogonType>",
    "<RunLevel>LeastPrivilege</RunLevel>\n    </Principal>",
    "<WakeToRun>false</WakeToRun>\n",
)
# notis.rs får bara skriva programmets namn och bild i registret, för den
# inloggade användaren. Inget annat i Windows ändras.
NOTISER = "src-tauri/src/notis.rs"
BARA_NOTIS = re.compile(
    r"\bfs::|\bFile\b|\bOpenOptions\b|\bCommand\b|\bReg(?!SetKeyValueW\b|istry\b)\w+|HKEY_(?!CURRENT_USER\b)\w+"
)
NOTISKRAV = (
    "unsafe {",
    "RegSetKeyValueW(\n                HKEY_CURRENT_USER,\n"
    '                w!(r"Software\\Classes\\AppUserModelId\\se.bildsynk.app"),',
    '[(w!("DisplayName"), h!("Pixynk")), (w!("IconUri"), &bild)]',
)
# De enda som får använda flytta.rs och radera.rs.
FAR_FLYTTA = {
    "crates/kopiera/src/angra.rs",
    "crates/kopiera/src/papperskorg.rs",
    "crates/kopiera/src/prov_papperskorg.rs",
    "crates/kopiera/src/lib.rs",
}
# Får bara ta bort tomma mappar, aldrig en fil.
TOMMER = "crates/kopiera/src/tomma.rs"
# Behöver bara skapa mappen för historiken, och kontrollera ett namn.
FLYTTANVANDNING = re.compile(r"\b(?:flytta::(?!mappar\b|trygg\b)|radera::|remove_file|remove_dir)\w*")


def granska(fil: Path) -> list[str]:
    namn = fil.as_posix()
    text = fil.read_text("utf-8")
    fel = []
    for traff in AVSTANGT.finditer(text):
        for sparr in SPARRAR:
            if sparr in traff[1] and sparr not in UNDANTAG.get(namn, set()):
                fel.append(f"{namn}: stänger av {sparr}")
    if namn == STARTAR:
        if text.count("Command::new") != 1:
            fel.append(f"{namn}: ska starta exakt ett program")
        for traff in BARA_STARTA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
        if 'const PERL: &str = "/usr/bin/perl";' not in text:
            fel.append(f"{namn}: ExifTool ska köras med macOS egen Perl")
    if namn in MAC_TILLATET:
        # Testerna sist i filen får skapa sina egna påhittade filer.
        koden = text.split("#[cfg(test)]")[0]
        namnen = [traff for monster in MAC_NAMN for traff in monster.findall(koden)]
        for block in MAC_EXTERN.findall(koden):
            namnen += re.findall(r"\bfn (\w+)", block)
        for anrop in MAC_ANROP.findall(koden):
            namnen += MAC_METOD.findall(anrop)
        if koden.count("msg_send![") != len(MAC_ANROP.findall(koden)):
            fel.append(f"{namn}: ett anrop går inte att granska")
        for okant in sorted(set(namnen) - MAC_TILLATET[namn]):
            fel.append(f"{namn}: använder {okant}")
        for traff in MAC_ALDRIG.finditer(koden):
            fel.append(f"{namn}: använder {traff[0]}")
    elif namn.endswith("_mac.rs") and namn != FLYTTAR_MAC:
        fel.append(f"{namn}: saknas i MAC_TILLATET")
    if namn == AVKODAR:
        for traff in BARA_AVKODA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
        nekar = re.findall(r"fn (?:Write|SetSize)\(.*?\{\s*(.*?)\s*\}", text, re.S)
        if len(nekar) != 2 or not all("STG_E_ACCESSDENIED" in svar for svar in nekar):
            fel.append(f"{namn}: strömmen ska neka all skrivning")
    if namn == KOPIERAR:
        if text.count("Command::new") != 1:
            fel.append(f"{namn}: ska starta exakt ett program")
        for traff in BARA_KOPIERA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
        lista = re.search(r"const FASTA: .*?= &\[(.*?)\n\];", text, re.S)
        fasta = re.findall(r'^\s*"([^"]*)",', lista[1] if lista else "", re.M)
        if len(fasta) != len(RCLONE_FASTA) or set(fasta) != RCLONE_FASTA:
            fel.append(f"{namn}: argumenten till rclone är ändrade")
        for krav in ('.arg("copy")', '.arg("--backup-dir")', ".args(FASTA)", ".env_clear()"):
            if text.count(krav) != 1:
                fel.append(f"{namn}: saknar {krav}")
    if namn == LAGRAR:
        for krav in ("fs::remove_file(", "fs::rename("):
            if text.count(krav) != 1:
                fel.append(f"{namn}: ska ha exakt ett {krav}")
        for traff in BARA_LAGRA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    if namn == SCHEMA:
        if text.count("Command::new") != 1:
            fel.append(f"{namn}: ska starta exakt ett program")
        for krav in SCHEMAKRAV:
            if krav not in text:
                fel.append(f"{namn}: saknar {krav}")
        for traff in BARA_SCHEMA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    if namn == NOTISER:
        for krav in NOTISKRAV:
            if text.count(krav) != 1:
                fel.append(f"{namn}: ska ha exakt ett {krav}")
        for traff in BARA_NOTIS.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    if namn == LOGGAR:
        for traff in BARA_LOGGA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    if "flytta_mac::" in text and namn not in (FLYTTAR, "crates/kopiera/src/prov_papperskorg.rs"):
        fel.append(f"{namn}: använder flytta_mac")
    if not namn.startswith("crates/kopiera/") and namn not in FAR_KOPIERA:
        for traff in KOPIERINGEN.finditer(text):
            fel.append(f"{namn}: använder kopieringen ({traff[0]})")
    if namn == FLYTTAR:
        if text.count("MoveFile") != 2 or text.count(FLYTTEN) != 1:
            fel.append(f"{namn}: flytten är ändrad")
        if text.count("fs::create_dir(") != 1:
            fel.append(f"{namn}: ska skapa mappar på exakt ett ställe")
        for traff in BARA_FLYTTA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    if namn == FLYTTAR_MAC:
        for krav in MAC_FLYTTEN:
            if text.count(krav) != 1:
                fel.append(f"{namn}: flytten är ändrad ({krav.strip().splitlines()[0]})")
        anrop = Counter(re.findall(r"\b(?:libc|File|fs)::(?:\{[^}]*\}|\w+)", text))
        if anrop != MAC_FLYTTENS_ANROP or re.search(r"\bOpenOptions\b|\bCommand\b|\bextern\b|\buse libc\b", text):
            fel.append(f"{namn}: använder något nytt ({dict(anrop)})")
    if namn == RADERAR:
        for krav in ("fs::remove_file(", "fs::remove_dir(", "fn kontrollera_korg("):
            if text.count(krav) != 1:
                fel.append(f"{namn}: ska ha exakt ett {krav}")
        # `fil` och `stada` kontrollerar mappen. `tom_mapp` rör aldrig en fil,
        # och `stada_nya` når bara den. `halv_kopia` raderar bara rclones
        # halvfärdiga kopior.
        if (
            text.count("kontrollera_korg(korg)") != 2
            or re.findall(r"pub(?:\(\w+\))? fn (\w+)", text) != ["fil", "halv_kopia", "tom_mapp", "stada_nya", "stada"]
            or not re.search(
                r"fn halv_kopia\(sida: &Diskkalla, sokvag: &Path\)[^{]*\{\n    trygg\(sokvag\)\?;\n"
                r"(?:(?!\n}).)*and_then\(halvfardig\)\.is_none\(\) \{\n        return Err\(",
                text,
                re.S,
            )
            or "poster.is_empty())\n        && fs::remove_dir(" not in text
            or not re.search(r"fn stada_nya\((?:(?!\n}).)*tom_mapp\(sida, mapp\);\n    }\n}", text, re.S)
        ):
            fel.append(f"{namn}: spärren för papperskorgen är ändrad")
        if "if !ar_korg(&namn) {" not in text:
            fel.append(f"{namn}: spärren för papperskorgen är ändrad")
        for traff in BARA_RADERA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    elif namn.startswith("crates/kopiera/") and namn not in FAR_FLYTTA | {FLYTTAR_MAC}:
        for traff in FLYTTANVANDNING.finditer(text):
            if namn == TOMMER and traff[0] == "radera::tom_mapp":
                continue
            fel.append(f"{namn}: använder {traff[0]}")
    # Namnen som räknas som en papperskorg, där radera.rs får ta bort filer.
    if namn == "crates/karna/src/filter.rs" and (
        "pub const KORGNAMN: [&str; 3] = [PAPPERSKORG, TRASHBIN, BILDSYNK_KORG];" not in text
        or "KORGNAMN.contains(&namn) || namn == UNDANLAGT\n}" not in text
    ):
        fel.append(f"{namn}: papperskorgens namn är ändrade")
    if namn == MARKER:
        for traff in BARA_MARKA.finditer(text):
            fel.append(f"{namn}: använder {traff[0]}")
    tillatna = {FLYTTAR: "MoveFileExW", MARKER: "SetFileAttributesW"}
    for traff in FORBJUDET.finditer(text):
        if traff[0] != tillatna.get(namn):
            fel.append(f"{namn}: använder {traff[0]}")
    return fel


def main() -> int:
    filer = [f for mapp in ("crates", "src-tauri") for f in Path(mapp).rglob("*.rs")]
    fel = [rad for fil in sorted(filer) for rad in granska(fil)]
    for rad in fel:
        print(rad)
    # Appen får aldrig bero på det som skapar testmappar, utom i testerna.
    for paket in ("src-tauri", "crates/tjanst", "crates/karna"):
        text = Path(paket, "Cargo.toml").read_text("utf-8")
        if "testdata" in text.split("[dev-dependencies]")[0]:
            fel.append("testdata")
            print(f"{paket}/Cargo.toml: appen beror på testdata")
        if paket in BARA_LASA and "kopiera" in text:
            fel.append("kopiera")
            print(f"{paket}/Cargo.toml: delen som jämför får inte bero på kopieringen")
    print(f"Skrivskyddet kontrollerat i {len(filer)} filer, {len(fel)} fel")
    return 1 if fel else 0


if __name__ == "__main__":
    sys.exit(main())
