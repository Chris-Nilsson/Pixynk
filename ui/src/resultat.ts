// Översikten efter en jämförelse: antal, varningar och det som inte lästes.

import type { Mappar, Parresultat, Sammanfattning, Sidsumma } from "./api.js";
import { el } from "./dom.js";
import { antal, lokal, t, tal, tt } from "./sprak.js";

/** Räknas som i Utforskaren: 1 KB är 1024 byte. */
export function storlek(byte: number): string {
  const enheter = [t("byte", "bytes"), "KB", "MB", "GB", "TB"];
  let i = 0;
  while (byte >= 1024 && i < enheter.length - 1) {
    byte /= 1024;
    i++;
  }
  const decimaler = i > 0 && byte < 100 ? 1 : 0;
  return `${byte.toLocaleString(lokal(), { maximumFractionDigits: decimaler })} ${enheter[i]}`;
}

export function mappnamn(par: Mappar): string {
  return `${par.a.sokvag} ${t("och", "and")} ${par.b.sokvag}`;
}

const FORTSATT = [
  "Kontrollsummor som redan är klara används igen om du jämför inom sju dagar.",
  "Checksums that are already done are reused if you compare within seven days.",
] as const;

type Rad = [text: string, filer: number, mangd: [number, number], klass?: string];

/** Allt som skiljer. Varje fil är med på exakt en rad. */
function rader(s: Sammanfattning): Rad[] {
  const m = s.mangder;
  const rader: Rad[] = [
    [t("Innehållet skiljer", "Content differs"), s.innehall, m.innehall],
    [
      t(
        "Olika, men det gick inte att se om bilden skiljer",
        "Different, but it was not possible to tell whether the picture differs",
      ),
      s.okand_bilddata,
      m.okand_bilddata,
    ],
    [t("Kunde inte läsas", "Could not be read"), s.kunde_inte_lasas, m.kunde_inte_lasas],
    [
      t(
        "Går inte att bedöma, eftersom en mapp inte kunde läsas",
        "Cannot be assessed, because a folder could not be read",
      ),
      s.okanda,
      m.okanda,
    ],
    [
      t(
        "Samma namn förutom stora och små bokstäver",
        "Same name apart from upper and lower case",
      ),
      s.krockar,
      m.krockar,
    ],
    [
      t("Bara bildinformation skiljer", "Only picture information differs"),
      s.bara_bildinformation,
      m.bara_bildinformation,
    ],
    [t("Bara datum skiljer", "Only dates differ"), s.bara_datum, m.bara_datum],
    [t("Bara i Källa", "Only in Source"), s.bara_pa_a, m.bara_pa_a, "kalla"],
    [t("Bara i Mål", "Only in Target"), s.bara_pa_b, m.bara_pa_b, "mal"],
  ];
  return rader.filter(([, filer]) => filer > 0);
}

const sidnamn = (b: boolean) => (b ? t("Mål", "Target") : t("Källa", "Source"));

/** Hur många filer som skiljer, och hur mycket data det är på varje sida. */
function mangdtabell(s: Sammanfattning): HTMLElement {
  const alla = rader(s);
  const summa = alla.reduce<[number, number, number]>(
    ([n, a, b], [, filer, mangd]) => [n + filer, a + mangd[0], b + mangd[1]],
    [0, 0, 0],
  );
  const mangd = (byte: number) => (byte === 0 ? "–" : storlek(byte));
  const rad = ([text, filer, [a, b], klass]: Rad, extra = "") =>
    el(
      "tr",
      { className: extra },
      el("th", { scope: "row", className: klass ?? "" }, text),
      ...[tal(filer), mangd(a), mangd(b), mangd(a + b)].map((varde) => el("td", {}, varde)),
    );
  const lika: [number, number] = [s.a.storlek - summa[1], s.b.storlek - summa[2]];
  return el(
    "table",
    { className: "mangder" },
    el(
      "tr",
      {},
      el("td"),
      el("th", { scope: "col" }, t("Filer", "Files")),
      el("th", { scope: "col", className: "kalla" }, sidnamn(false)),
      el("th", { scope: "col", className: "mal" }, sidnamn(true)),
      el("th", { scope: "col" }, t("Totalt", "Total")),
    ),
    ...alla.map((r) => rad(r)),
    rad([t("Summa som skiljer", "Total that differs"), summa[0], [summa[1], summa[2]]], "summa"),
    ...(s.ser_likadana_ut > 0
      ? [rad([t("Ser likadana ut", "Look the same"), s.ser_likadana_ut, lika], "lika")]
      : []),
  );
}

/** Mappar utan filer räknas för sig, så att filerna stämmer med andra program. */
function tommaMappar({ tomma_pa_a: a, tomma_pa_b: b }: Sammanfattning): HTMLElement[] {
  if (a + b === 0) return [];
  const delar = [
    ...(a > 0 ? [t(`${tal(a)} bara i Källa`, `${tal(a)} only in Source`)] : []),
    ...(b > 0 ? [t(`${tal(b)} bara i Mål`, `${tal(b)} only in Target`)] : []),
  ];
  return [el("p", {}, el("b", {}, t("Tomma mappar: ", "Empty folders: ")), delar.join(", "))];
}

/** Så många mappar visas direkt. Resten går att fälla ut. */
const FA_MAPPAR = 8;

/** Mapparna med många filer som bara finns på den ena sidan, störst först. */
function mapptabeller(s: Sammanfattning): HTMLElement[] {
  if (s.samlingar.length === 0) return [];
  const tabell = (mappar: Sammanfattning["samlingar"]) =>
    el(
      "table",
      { className: "mappar" },
      el(
        "tr",
        {},
        el("th", { scope: "col" }, t("Mapp", "Folder")),
        el("th", { scope: "col" }, t("Filer", "Files")),
        el("th", { scope: "col" }, t("Storlek", "Size")),
      ),
      ...mappar.map((m) =>
        el(
          "tr",
          {},
          el(
            "td",
            {},
            m.mapp || t("Direkt i den valda mappen", "Directly in the selected folder"),
            ...(m.mappen_saknas ? [] : [" ", el("span", { className: "tyst" }, t("(en del av filerna)", "(some of the files)"))]),
          ),
          el("td", {}, tal(m.antal)),
          el("td", {}, storlek(m.storlek)),
        ),
      ),
    );
  const sidor = [false, true].flatMap((b) => {
    const mappar = s.samlingar.filter((m) => m.b === b).sort((x, y) => y.storlek - x.storlek);
    if (mappar.length === 0) return [];
    const resten = mappar.slice(FA_MAPPAR);
    return [
      el(
        "div",
        { className: `sida ${b ? "mal" : "kalla"}` },
        el("h4", {}, b ? t("Bara i Mål", "Only in Target") : t("Bara i Källa", "Only in Source")),
        tabell(mappar.slice(0, FA_MAPPAR)),
        ...(resten.length > 0
          ? [
              el(
                "details",
                {},
                el("summary", {}, antal(resten.length, t("mapp till", "more folder"), t("mappar till", "more folders"))),
                tabell(resten),
              ),
            ]
          : []),
      ),
    ];
  });
  return [
    el(
      "p",
      { className: "varning" },
      t(
        "De här mapparna saknas på den andra sidan, eller har många filer som bara finns på den ena sidan. Filerna kan vara nya, eller ha raderats på den andra sidan.",
        "These folders are missing on the other side, or have many files that are only on one side. The files may be new, or may have been deleted on the other side.",
      ),
    ),
    el("div", { className: "sidor" }, ...sidor),
  ];
}

/** En lista som kan vara avkortad. `totalt` är hela antalet. */
function lista(rader: string[], totalt: number): HTMLElement {
  const ruta = el("ul", {}, ...rader.map((rad) => el("li", {}, rad)));
  const fler = totalt - rader.length;
  if (fler > 0) ruta.append(el("li", {}, t(`och ${tal(fler)} till`, `and ${tal(fler)} more`)));
  return ruta;
}

function sida(namn: string, klass: string, s: Sidsumma): HTMLElement {
  const ruta = el(
    "div",
    { className: `sida ${klass}` },
    el("h4", {}, namn),
    el("p", {}, `${antal(s.antal, t("fil", "file"), t("filer", "files"))}, ${storlek(s.storlek)}`),
  );
  const dolda = s.dolda.filter((d) => d.filer > 0 || d.mappar > 0 || d.ofullstandigt);
  if (dolda.length > 0) {
    /** Filer och mappar var för sig, till exempel "349 filer och 1 mapp". */
    const text = (filer: number, mappar: number) =>
      [
        ...(filer > 0 || mappar === 0 ? [antal(filer, t("fil", "file"), t("filer", "files"))] : []),
        ...(mappar > 0 ? [antal(mappar, t("mapp", "folder"), t("mappar", "folders"))] : []),
      ].join(t(" och ", " and "));
    const summa = (vad: "filer" | "mappar") => dolda.reduce((hittills, d) => hittills + d[vad], 0);
    ruta.append(
      el(
        "details",
        {},
        el(
          "summary",
          {},
          t("Dolda av filtret: ", "Hidden by the filter: ") + text(summa("filer"), summa("mappar")),
        ),
        el(
          "ul",
          {},
          ...dolda.map((d) => {
            const minst = d.ofullstandigt ? t("minst ", "at least ") : "";
            return el(
              "li",
              {},
              el(
                "details",
                {},
                el("summary", {}, `${d.monster}: ${minst}${text(d.filer, d.mappar)}`),
                lista(d.namn, d.filer),
              ),
            );
          }),
        ),
      ),
    );
  }
  if (s.bortvalda > 0) {
    const text = antal(
      s.bortvalda,
      t("bortvald mapp är inte jämförd", "deselected folder was not compared"),
      t("bortvalda mappar är inte jämförda", "deselected folders were not compared"),
    );
    ruta.append(el("p", {}, text));
  }
  if (s.antal_orimlig_tid > 0) {
    const filer = antal(
      s.antal_orimlig_tid,
      t(
        "fil med ändringsdatum före 1980 eller i framtiden",
        "file with a modified date before 1980 or in the future",
      ),
      t(
        "filer med ändringsdatum före 1980 eller i framtiden",
        "files with a modified date before 1980 or in the future",
      ),
    );
    ruta.append(
      el(
        "details",
        { className: "varning" },
        el("summary", {}, filer),
        lista(s.orimlig_tid, s.antal_orimlig_tid),
      ),
    );
  }
  if (s.antal_olasta > 0) {
    ruta.append(
      el(
        "details",
        { open: true, className: "varning" },
        el("summary", {}, antal(
            s.antal_olasta,
            t("plats lästes inte", "place was not read"),
            t("platser lästes inte", "places were not read"),
          ),
        ),
        lista(
          s.olasta.map((o) => `${o.sokvag}: ${tt(o.orsak)}`),
          s.antal_olasta,
        ),
      ),
    );
  }
  return ruta;
}

export function byggOversikt(par: Mappar, svar: Parresultat): HTMLElement {
  const kort = el(
    "section",
    { className: "oversikt" },
    el("h3", {}, mappnamn(par)),
    ...svar.varningar.map((v) => el("p", { className: "varning" }, tt(v))),
  );
  if (svar.utfall === "avbruten") {
    kort.append(
      el(
        "p",
        {},
        t(
          "Jämförelsen stoppades. Det finns inget resultat för de här mapparna. " + FORTSATT[0],
          "The comparison was stopped. There is no result for these folders. " + FORTSATT[1],
        ),
      ),
    );
  } else if ("gick_inte" in svar.utfall) {
    const orsak = tt(svar.utfall.gick_inte);
    kort.append(
      el(
        "p",
        { className: "fel" },
        t(
          `Mapparna jämfördes inte. ${orsak}. Det säger inget om vilka filer som finns. ${FORTSATT[0]}`,
          `The folders were not compared. ${orsak}. This says nothing about which files exist. ${FORTSATT[1]}`,
        ),
      ),
    );
  } else {
    const s = svar.utfall.klar;
    kort.append(
      mangdtabell(s),
      ...tommaMappar(s),
      ...mapptabeller(s),
      el("div", { className: "sidor" }, sida(sidnamn(false), "kalla", s.a), sida(sidnamn(true), "mal", s.b)),
    );
  }
  return kort;
}
