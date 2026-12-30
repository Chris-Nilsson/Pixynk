// Resultatvyn: en kort lista till vänster och den valda filen till höger.

import {
  exportera,
  lika as hamtaLika,
  kopieringsval,
  visaIUtforskaren,
  type Kategori,
  type Kopieringsrapport,
  type Lika,
  type Mappar,
  type Parresultat,
  type Profil,
  type Rad,
  type Sammanfattning,
  type Till,
  type Version,
} from "./api.js";
import { byggAvdelare } from "./avdelare.js";
import { glomBilder, storBild, visaBild } from "./bilder.js";
import { alternativ, el, knapp } from "./dom.js";
import { dela, gruppera, mapptext } from "./grupper.js";
import type { Uppdrag } from "./kopiering.js";
import { klockslag, lyckades, rapportrubrik } from "./kopieringsrapport.js";
import { innehall } from "./andring.js";
import { valjMappIRuta } from "./mappval.js";
import { korgikon, type Flytt, type Slangd } from "./papperskorg.js";
import { byggOversikt, mappnamn, storlek } from "./resultat.js";
import { avbrytLasning, glomSkillnader, grundrader, Skillnadsvy } from "./skillnad.js";
import { feltext, lokal, sprak, t, tal, tt } from "./sprak.js";
import { alltTillatet, fragaOmTillat } from "./tillat.js";

const MAPPHOJD = 60;
const RADHOJD = 62;
/** Så höga bilder begärs till listan. */
const MINIATYR = 120;

type Filter = "granska" | "alla" | "markerade" | "kopierade" | "slangda" | "mappar" | Kategori;
type Ordning = "viktigast" | "mapp" | "andrad" | "storlek";
/** En rad i listan: en mapprubrik, eller numret på en rad i resultatet. */
type Mapprad = { mapp: string; filer: number[] };
type Listrad = Mapprad | number;

function fil(rad: Rad): Version {
  const version = rad.a ?? rad.b;
  if (!version) throw new Error("Raden saknar fil");
  return version;
}

function filtyp(rad: Rad): string {
  const namn = dela(fil(rad).sokvag)[1];
  const punkt = namn.lastIndexOf(".");
  return punkt > 0 && fil(rad).storlek !== null ? namn.slice(punkt + 1).toUpperCase() : "";
}

/** Klassen som ger sidans färg. Sidan står alltid också i ord. */
const sidklass = (b: boolean) => (b ? "mal" : "kalla");

/** Sidan för en fil som bara finns på ett ställe. */
function ensamSida(rad: Rad): boolean | null {
  return rad.a && rad.b ? null : rad.b !== null;
}

/** Det som har hänt med ett par mappar sedan jämförelsen, per radnummer. */
interface Parval {
  markerade: Map<number, Till>;
  kopierade: Map<number, Till>;
  /** Raderna med en fil som är flyttad till papperskorgen, och från vilken sida. */
  slangda: Map<number, Till | "bada">;
  /** Filerna som ser likadana ut, när de är hämtade. De ligger efter de andra raderna. */
  lika: Rad[] | null;
  /** Raden för varje fil i kopieringarna, efter rapportens tid. */
  kopieringar: Map<string, number[]>;
  /** Den senaste kopieringen. */
  rapport: Kopieringsrapport | null;
  /** Antalet filer som är återställda eller ångrade men inte finns i listan. */
  inaktuella: number;
}

/** Rapporterna skriver mappen med ett avslutande snedstreck. */
const sammaMapp = (a: string, b: string) =>
  a.replace(/\\+$/, "").toLowerCase() === b.replace(/\\+$/, "").toLowerCase();

/** Finns kvar när språket byts, och försvinner med resultatet. */
const allaVal = new WeakMap<Parresultat[], Parval[]>();

/** Raderna som skiljer, och efter dem filerna som ser likadana ut. */
function allaRader(svar: Parresultat, val: Parval): Rad[] {
  const utfall = svar.utfall;
  if (typeof utfall !== "object" || !("klar" in utfall)) return [];
  return val.lika ? [...utfall.klar.rader, ...val.lika] : utfall.klar.rader;
}

function likarad(fil: Lika): Rad {
  const version = (n: 0 | 1, sokvag: string): Version => ({
    sokvag,
    bild: fil.bild[n],
    storlek: fil.storlek,
    andrad: fil.andrad[n],
    fotodatum: null,
    kamera: null,
    matt: null,
  });
  return {
    kategori: "lika",
    granska: false,
    vad: null,
    varningar: [],
    bast: null,
    forslag: null,
    nekas: fil.nekas ?? null,
    a: version(0, fil.sokvag),
    b: version(1, fil.sokvag_b ?? fil.sokvag),
  };
}

/** Det som vyn ber resten av fönstret om. */
export interface Fonster {
  tillbaka(): void;
  kopiera(uppdrag: Pick<Uppdrag, "par" | "mappar" | "rader" | "val" | "klar">): void;
  flytta(flytt: Omit<Flytt, "tillbaka">): void;
  papperskorg(par: number): void;
  visaRapport(rapport: Kopieringsrapport): void;
  jamforIgen(): void;
  /** Filen som ska vara vald, när bara filerna som väntar är jämförda. */
  start?: { par: number; sokvag: string; tillbaka: string };
}

/** Säger till vyn när något har ändrats på ett annat ställe. */
export interface Vy {
  /** `kopiering` är rapporten som ångrades, som den ser ut nu. */
  angrat(angring: Kopieringsrapport, kopiering: Kopieringsrapport): void;
  aterstallt(rapport: Kopieringsrapport): void;
}

/** Bygger vyn i `plats`. */
export function byggVy(
  plats: HTMLElement,
  profil: Profil,
  svar: Parresultat[],
  fonster: Fonster,
): Vy {
  glomBilder();
  glomSkillnader();
  const kategorier: Record<Kategori, string> = {
    fotodatum_pa_en_sida: t("Fotodatum på en sida", "Date taken on one side"),
    innehall: t("Innehållet skiljer", "Content differs"),
    gar_inte_att_bedoma: t("Går inte att bedöma", "Cannot be assessed"),
    bildinformation: t("Bildinformation", "Picture information"),
    datum: t("Bara datum", "Only dates"),
    bara_pa_a: t("Bara i Källa", "Only in Source"),
    bara_pa_b: t("Bara i Mål", "Only in Target"),
    lika: t("Ser likadana ut", "Look the same"),
  };

  const parval =
    allaVal.get(svar) ??
    svar.map(
      (): Parval => ({
        markerade: new Map(),
        kopierade: new Map(),
        slangda: new Map(),
        lika: null,
        kopieringar: new Map(),
        rapport: null,
        inaktuella: 0,
      }),
    );
  allaVal.set(svar, parval);
  const markerade = () => parval[par]!.markerade;
  const kopierade = () => parval[par]!.kopierade;
  const slangda = () => parval[par]!.slangda;
  /** Raden visar inte längre hur det ser ut på disken. */
  const gjord = (i: number) => kopierade().has(i) || slangda().has(i);

  let par = 0;
  let rader: Rad[] = [];
  let filter: Filter = "granska";
  let vald: number | null = null;
  let listrader: Listrad[] = [];
  /** Var varje listrad börjar, och sist hela höjden. */
  let hojder: number[] = [0];
  /** Radnumren i den ordning de visas, även i hopfällda mappar. */
  let ordnade: number[] = [];
  // Mapparna är hopfällda från början, men det man söker efter ska synas.
  const oppnade = new Set<string>();
  const stangda = new Set<string>();
  const soker = () => sok.value.trim() !== "";
  const arOppen = (mapp: string) => (soker() ? !stangda.has(mapp) : oppnade.has(mapp));
  function vik(mapp: string, oppen: boolean): void {
    const [bort, till] = oppen ? [stangda, oppnade] : [oppnade, stangda];
    bort.delete(mapp);
    till.add(mapp);
  }

  const sammanfattning = el("p", { className: "tyst" });
  const meddelande = el("p", { role: "status" });
  const filterknappar = el("div", { className: "filter" });
  const sok = el("input", {
    type: "search",
    placeholder: t("Sök fil eller mapp", "Search file or folder"),
    ariaLabel: t("Sök", "Search"),
  });
  const typval = el("select", { className: "typval", ariaLabel: t("Filtyp", "File type") });
  const ordning = el(
    "select",
    { ariaLabel: t("Ordning", "Order") },
    el("option", { value: "viktigast" }, t("Viktigast först", "Priority")),
    el("option", { value: "mapp" }, t("Mapp", "Folder")),
    el("option", { value: "andrad" }, t("Senast ändrad", "Last modified")),
    el("option", { value: "storlek" }, t("Störst", "Largest")),
  );
  const parlista = el(
    "select",
    { className: "parval", ariaLabel: t("Mappar", "Folders"), hidden: svar.length < 2 },
    ...profil.par.map((p, i) => el("option", { value: String(i) }, mappnamn(p))),
  );
  const kopieraknapp = knapp("", () => void oppnaKopieringen(), "rapport");
  const oversiktsknapp = knapp(
    t("Tillbaka till översikten", "Back to the overview"),
    () => visaOversikt(),
    "oversiktsknapp bakat",
  );
  oversiktsknapp.title = t(
    "Visar tabellen med antal filer och storlek igen",
    "Shows the table with number of files and size again",
  );
  const korgknapp = knapp(t("Öppna papperskorgen", "Open the recycle bin"), () => fonster.papperskorg(par), "korglank");
  korgknapp.prepend(korgikon());
  const allaknapp = knapp(
    "",
    () => {
      if (filter === "markerade") satt(ordnade, null);
      else void markeraFlera(ordnade, t("listan", "the list"));
    },
    "alla",
  );
  /** Markerar allt som bara finns på den ena sidan, i hela paret. */
  const sidknappar = [false, true].map((b) =>
    knapp("", () => markeraSidan(b), `sidknapp ${sidklass(b)}`),
  );
  const kopierat = el("div", { className: "kopierat" });
  const inaktuellt = el("div", { className: "kopierat ofullstandig", role: "status" });
  const yta = el("div");
  const lista = el("div", {
    className: "lista",
    tabIndex: 0,
    role: "listbox",
    ariaLabel: t("Filer", "Files"),
  });
  const detalj = el("div", { className: "detalj" });

  function visaMeddelande(text: string, fel = false): void {
    meddelande.textContent = text;
    meddelande.className = fel ? "fel" : "tyst";
  }

  function passar(rad: Rad, i: number): boolean {
    if (filter === "markerade" || filter === "kopierade" || filter === "slangda") {
      if (!parval[par]![filter].has(i)) return false;
    } else if (filter === "alla") {
      if (rad.kategori === "lika") return false;
    } else {
      // Det som är kopierat skiljer inte längre.
      if (gjord(i)) return false;
      if (filter === "mappar" ? !rad.mapp : filter === "granska" ? !rad.granska : rad.mapp || rad.kategori !== filter) return false;
    }
    if (typval.value && filtyp(rad) !== typval.value) return false;
    const text = sok.value.trim().toLowerCase();
    return [rad.a, rad.b].some((v) => v?.sokvag.toLowerCase().includes(text));
  }

  function ordna(): void {
    const nummer = rader.flatMap((rad, i) => (passar(rad, i) ? [i] : []));
    const val = ordning.value as Ordning;
    const varde = (i: number) => fil(rader[i]!);
    if (val === "andrad" || val === "storlek") {
      nummer.sort((x, y) => {
        if (val === "storlek") return (varde(y).storlek ?? 0) - (varde(x).storlek ?? 0);
        const [a, b] = [varde(x).andrad ?? "", varde(y).andrad ?? ""];
        return a < b ? 1 : a > b ? -1 : 0;
      });
      listrader = nummer;
      ordnade = nummer;
      return;
    }
    // Raderna kommer viktigast först, så mappens första rad avgör dess plats.
    const grupper = gruppera(nummer, (i) => varde(i).sokvag);
    if (val === "mapp") grupper.sort(([a], [b]) => a.localeCompare(b, lokal(), { numeric: true }));
    listrader = [];
    for (const [mapp, i] of grupper) {
      listrader.push({ mapp, filer: i });
      if (arOppen(mapp)) for (const n of i) listrader.push(n);
    }
    ordnade = grupper.flatMap(([, i]) => i);
  }

  /** En fil som bara finns på ena sidan har bara en bild. */
  function sidor(rad: Rad): boolean[] {
    return [false, true].filter((b) => (b ? rad.b : rad.a) !== null);
  }

  function miniatyr(i: number, b: boolean): HTMLElement {
    const version = b ? rader[i]!.b : rader[i]!.a;
    const duk = el("canvas", { width: 1, height: 1 });
    if (rader[i]!.mapp) duk.className = "tom-mapp";
    else if (!version?.bild) duk.className = "saknas";
    else visaBild(duk, { par, rad: i, b }, MINIATYR);
    return duk;
  }

  /** Hur många av filerna som finns på varje sida, med ord och färg. */
  function sidantal(filer: number[]): HTMLElement[] {
    const antal = { kalla: 0, mal: 0, mappar: 0, skiljer: 0, lika: 0 };
    let saknas: boolean | null = null;
    for (const i of filer) {
      const rad = rader[i]!;
      const sida = ensamSida(rad);
      if (rad.mappen_saknas && sida !== null) saknas = !sida;
      if (rad.mapp) antal.mappar++;
      else if (sida !== null) antal[sidklass(sida) as "kalla" | "mal"]++;
      else if (rad.kategori === "lika") antal.lika++;
      else antal.skiljer++;
    }
    const delar: [string, number, string][] = [
      [sidnamn(false), antal.kalla, "sidmarke kalla"],
      [sidnamn(true), antal.mal, "sidmarke mal"],
      [t("Skiljer", "Differs"), antal.skiljer, "sidmarke"],
      [t("Tomma mappar", "Empty folders"), antal.mappar, "sidmarke"],
      [t("Ser likadana ut", "Look the same"), antal.lika, "sidmarke"],
    ];
    return [
      ...delar.filter(([, n]) => n > 0).map(([namn, n, className]) => el("span", { className }, `${namn} ${tal(n)}`)),
      ...(saknas === null
        ? []
        : [el("span", { className: "tyst" }, t(`Mappen saknas i ${sidnamn(saknas)}`, `The folder is missing in ${sidnamn(saknas)}`))]),
    ];
  }

  /** Visar om mappen är vald, helt eller delvis, och låter valet ångras. */
  function mappknappar(mapp: string, filer: number[]): HTMLElement[] {
    const klara = filer.filter(gjord).length;
    if (klara === filer.length) {
      const text = filer.every((i) => slangda().has(i))
        ? t("✓ I papperskorgen", "✓ In the recycle bin")
        : filer.every((i) => kopierade().has(i))
          ? t("✓ Kopierad", "✓ Copied")
          : t("✓ Klar", "✓ Done");
      return [el("span", { className: "klar" }, text)];
    }
    const angra = (text: string) => knapp(text, () => satt(filer, null));
    if (filter === "markerade") return [angra(t("Avmarkera", "Unmark"))];
    const namn = mapp || t("den valda mappen", "the selected folder");
    const slangbara = filer.some((i) => kanSlangas(i, "kallan") || kanSlangas(i, "malet"));
    const slangknapp = knapp("", () => void slang(filer, namn), "korgknapp");
    slangknapp.hidden = !slangbara;
    slangknapp.append(korgikon());
    slangknapp.title = t("Flytta filer till papperskorgen", "Move files to the recycle bin");
    slangknapp.ariaLabel = slangknapp.title;
    if (filter === "lika") return [slangknapp];
    const valda = filer.flatMap((i) => markerade().get(i) ?? []);
    const oppna = () => void markeraFlera(filer, namn);
    if (valda.length === 0) return [knapp(t("Markera", "Mark"), oppna), slangknapp];
    const alla = filer.length - klara;
    const hela = valda.length === alla && valda.every((till) => till === valda[0]);
    return [
      hela
        ? knapp(`✓ ${riktning(valda[0]!)}`, oppna, `vald ${sidklass(valda[0] === "malet")}`)
        : knapp(t(`${tal(valda.length)} av ${tal(alla)} valda`, `${tal(valda.length)} of ${tal(alla)} selected`), oppna, "delvis"),
      angra(t("Ångra", "Undo")),
      slangknapp,
    ];
  }

  function mapprad({ mapp, filer }: Mapprad): HTMLElement {
    const oppen = arOppen(mapp);
    const namn = mapptext(mapp);
    const knappar = el("div", { className: "mappknappar" }, ...mappknappar(mapp, filer));
    // Annars fälls mappen ihop samtidigt.
    knappar.addEventListener("click", (handelse) => handelse.stopPropagation());
    const element = el(
      "div",
      { className: "mapprad", ariaExpanded: String(oppen) },
      el("span", { className: "pil" }, oppen ? "▾" : "▸"),
      el("p", { title: namn }, namn),
      knappar,
      el("div", { className: "sidantal" }, ...sidantal(filer)),
    );
    element.addEventListener("click", () => {
      vik(mapp, !oppen);
      visaLista(false);
    });
    return element;
  }

  function filrad(i: number): HTMLElement {
    const rad = rader[i]!;
    const [mapp, namn] = dela(fil(rad).sokvag);
    const grupperad = ordning.value === "viktigast" || ordning.value === "mapp";
    const ensam = ensamSida(rad);
    const under = gjord(i)
      ? ""
      : rad.mapp
      ? t("Tom mapp", "Empty folder")
      : rad.bast
      ? t("Förslag: ", "Suggestion: ") + (rad.bast === "a" ? t("Källa", "Source") : t("Mål", "Target"))
      : rad.kategori === "datum"
        ? t("Samma innehåll, olika datum", "Same content, different dates")
        : rad.forslag
          ? t("Kan inte avgöras", "Cannot be decided")
          : filter === rad.kategori || ensam !== null
            ? (fil(rad).andrad ?? "")
            : kategorier[rad.kategori];
    const element = el(
      "div",
      { className: "filrad", role: "option", id: `rad${i}`, ariaSelected: String(i === vald) },
      el("div", { className: "mini" }, ...sidor(rad).map((b) => miniatyr(i, b))),
      el(
        "div",
        {},
        el("p", { title: namn }, el("b", {}, namn)),
        el(
          "p",
          { className: rad.bast ? "bast" : "tyst" },
          ...marke(i),
          ...(ensam === null
            ? []
            : [el("span", { className: `sidmarke ${sidklass(ensam)}` }, kategorier[rad.kategori])]),
          grupperad ? under : mapp || under,
        ),
      ),
    );
    if (filter === "markerade") {
      const angra = knapp(t("Avmarkera", "Unmark"), () => satt([i], null));
      angra.addEventListener("click", (handelse) => handelse.stopPropagation());
      element.append(angra);
    }
    element.addEventListener("click", () => valj(i));
    return element;
  }

  const riktning = (till: Till) =>
    till === "malet" ? t("Till Mål", "To Target") : t("Till Källa", "To Source");

  function marke(i: number): HTMLElement[] {
    const klar = kopierade().get(i);
    if (klar) return [el("span", { className: "marke klar" }, t("✓ Kopierad", "✓ Copied"))];
    const korg = slangda().get(i);
    if (korg) {
      const text =
        ensamSida(rader[i]!) !== null || korg === "bada"
          ? t("✓ I papperskorgen", "✓ In the recycle bin")
          : t(`✓ ${sidnamn(korg === "malet")} i papperskorgen`, `✓ ${sidnamn(korg === "malet")} in the recycle bin`);
      return [el("span", { className: "marke klar" }, text)];
    }
    const till = markerade().get(i);
    if (!till) return [];
    const [b, bada] = [till === "kallan", ensamSida(rader[i]!) === null];
    const text = bada ? t(`${sidnamn(b)} används`, `${sidnamn(b)} is used`) : riktning(till);
    return [el("span", { className: `marke ${sidklass(bada ? b : !b)}` }, text)];
  }

  /** Om filen finns på sidan som den ska kopieras från. */
  function kan(i: number, till: Till): boolean {
    const rad = rader[i]!;
    return !gjord(i) && rad.kategori !== "lika" && rad.nekas === null && (till === "malet" ? rad.a : rad.b) !== null;
  }

  /** `till` är null för att avmarkera. */
  function satt(nummer: number[], till: Till | null): void {
    for (const i of nummer) {
      if (till === null) markerade().delete(i);
      else if (kan(i, till)) markerade().set(i, till);
    }
    if (vald !== null) visaKopiering(vald);
    const visarMarkerade = filter === "markerade";
    visaFilter();
    if (visarMarkerade) {
      visaLista(false);
      return;
    }
    for (const [n, element] of synliga) {
      const i = listrader[n]!;
      if (typeof i === "number") {
        element.querySelector(".marke")?.remove();
        element.querySelector("p:last-child")!.prepend(...marke(i));
        continue;
      }
      const ny = mapprad(i);
      ny.style.top = element.style.top;
      element.replaceWith(ny);
      synliga.set(n, ny);
    }
  }

  const ersatts = (antal: number) =>
    antal === 0 ? "" : t(`, ${tal(antal)} ersätts`, `, ${tal(antal)} replaced`);
  const antalFiler = (antal: number) =>
    `${tal(antal)} ${antal === 1 ? t("fil", "file") : t("filer", "files")}`;

  /** Raderna i ord, med tomma mappar för sig. */
  const iOrd = (nummer: number[]) => innehall(nummer.map((i) => rader[i]!));

  /** Raderna som bara finns på en sida och som går att kopiera därifrån. */
  function sidrader(b: boolean): number[] {
    const till = b ? "kallan" : "malet";
    return rader.flatMap((rad, i) => (ensamSida(rad) === b && kan(i, till) ? [i] : []));
  }

  /** Markerar allt på sidan, eller avmarkerar det om allt redan är markerat. */
  function markeraSidan(b: boolean): void {
    const nummer = sidrader(b);
    if (nummer.every((i) => markerade().has(i))) {
      satt(nummer, null);
      visaMeddelande("");
      return;
    }
    const till = b ? "kallan" : "malet";
    satt(nummer, till);
    const bada = rader.filter((rad, i) => ensamSida(rad) === null && rad.kategori !== "lika" && !gjord(i)).length;
    visaMeddelande(
      t(
        `${iOrd(nummer)} från ${b ? "Mål" : "Källa"} är markerade.`,
        `${iOrd(nummer)} from the ${b ? "target" : "source"} marked.`,
      ) +
        (bada > 0
          ? t(
              ` ${antalFiler(bada)} som finns på båda sidor väljs för hand.`,
              ` ${antalFiler(bada)} on both sides must be chosen by hand.`,
            )
          : ""),
    );
  }

  async function markeraFlera(nummer: number[], vad: string): Promise<void> {
    const val: [string, Till | "inget"][] = [];
    for (const till of ["malet", "kallan"] as const) {
      const gar = nummer.filter((i) => kan(i, till));
      if (gar.length === 0) continue;
      const finns = gar.filter((i) => rader[i]!.a && rader[i]!.b).length;
      val.push([`${riktning(till)}: ${iOrd(gar)}${ersatts(finns)}`, till]);
    }
    if (nummer.some((i) => markerade().has(i))) {
      val.push([t("Avmarkera", "Unmark"), "inget"]);
    }
    const nekade = nummer.filter((i) => rader[i]!.nekas !== null).length;
    const text =
      t(`Vad ska kopieras i ${vad}?`, `What should be copied in ${vad}?`) +
      (nekade > 0
        ? t(` ${antalFiler(nekade)} kan inte markeras.`, ` ${antalFiler(nekade)} cannot be marked.`)
        : "");
    const valt = await alternativ(text, val);
    if (!valt) return;
    satt(nummer, valt === "inget" ? null : valt);
  }

  /** Om filen på `sida` går att flytta till papperskorgen. */
  function kanSlangas(i: number, sida: Till): boolean {
    const rad = rader[i]!;
    return (
      !kopierade().has(i) && !rad.mapp && rad.nekas === null && (sida === "malet" ? rad.b : rad.a) !== null && !borta(i, sida)
    );
  }

  /** Om filen på `sida` ligger i papperskorgen. */
  function borta(i: number, sida: Till): boolean {
    const korg = slangda().get(i);
    return korg === sida || korg === "bada";
  }

  /** Visar vad som ska till papperskorgen. Inget flyttas förrän användaren säger till där. */
  async function slang(nummer: number[], vad: string, sida: Till | null = null): Promise<void> {
    visaMeddelande("");
    const pa = (till: Till) => nummer.filter((i) => kanSlangas(i, till));
    const val = (["kallan", "malet"] as const).flatMap((till): [string, Till | "bada"][] => {
      const n = pa(till).length;
      return n === 0 ? [] : [[t(`Från ${sidnamn(till === "malet")}: ${antalFiler(n)}`, `From ${sidnamn(till === "malet")}: ${antalFiler(n)}`), till]];
    });
    if (val.length === 2 && nummer.every((i) => rader[i]!.kategori === "lika")) {
      const n = pa("kallan").length + pa("malet").length;
      val.push([t(`Från båda: ${antalFiler(n)}`, `From both: ${antalFiler(n)}`), "bada"]);
    }
    if (val.length === 0) {
      visaMeddelande(
        t(
          "Filerna kan inte flyttas härifrån. Jämför igen om du har ändrat något.",
          "The files cannot be moved from here. Compare again if you have changed something.",
        ),
        true,
      );
      return;
    }
    const till =
      sida ??
      (val.length === 1
        ? val[0]![1]
        : await alternativ(
            t(`Vad i ${vad} ska flyttas till papperskorgen?`, `What in ${vad} should be moved to the recycle bin?`),
            val,
          ));
    if (!till) return;
    const nu = parval[par]!;
    fonster.flytta({
      par,
      mappar: profil.par[par]!,
      rader,
      val: (["kallan", "malet"] as const)
        .filter((sidan) => till === sidan || till === "bada")
        .flatMap((sidan) => pa(sidan).map((rad): Slangd => ({ rad, till: sidan }))),
      borta,
      klar(flyttade) {
        for (const { rad, till: sidan } of flyttade) {
          nu.slangda.set(rad, nu.slangda.has(rad) ? "bada" : sidan);
          nu.markerade.delete(rad);
        }
        ritaOm();
        visaMeddelande(
          t(`✓ ${antalFiler(flyttade.length)} i papperskorgen.`, `✓ ${antalFiler(flyttade.length)} in the recycle bin.`),
        );
      },
    });
  }

  /** Visar listorna och översikten på nytt när något har ändrats på disken. */
  function ritaOm(): void {
    visaKopierat();
    visaInaktuellt();
    visaFilter();
    visaLista(false);
    visaOversikt();
  }

  /** Om en av två versioner ska väljas. Då står valet under bilderna. */
  const valjsVersion = (i: number) =>
    ensamSida(rader[i]!) === null && rader[i]!.kategori !== "lika" && rader[i]!.nekas === null && !gjord(i);

  /** Valet för en enda fil. */
  const kopiering = el("div");
  /** Platsen för "Används" eller "Ersätts" på varje sida. */
  const versionsmarken = [el("span"), el("span")] as const;
  function visaKopiering(i: number): void {
    const rad = rader[i]!;
    kopiering.className = valjsVersion(i) ? "versionsval" : "kopiering";
    for (const plats of versionsmarken) {
      plats.className = "";
      plats.textContent = "";
    }
    if (rad.nekas) {
      kopiering.replaceChildren(el("p", { className: "tyst" }, tt(rad.nekas)));
      return;
    }
    const korg = slangda().get(i);
    if (korg) {
      const mal = korg === "malet";
      kopiering.replaceChildren(
        el(
          "p",
          { className: "klar" },
          korg === "bada"
            ? t("✓ Filerna i Källa och Mål ligger i papperskorgen", "✓ The files in Source and Target are in the recycle bin")
            : t(`✓ Filen i ${sidnamn(mal)} ligger i papperskorgen`, `✓ The file in ${sidnamn(mal)} is in the recycle bin`),
        ),
        el("p", { className: "tyst" }, t("Uppgifterna visar läget före flytten.", "The details show the state before the move.")),
      );
      return;
    }
    const klar = kopierade().get(i);
    if (klar) {
      kopiering.replaceChildren(
        el(
          "p",
          { className: "klar" },
          klar === "malet" ? t("✓ Kopierad till Mål", "✓ Copied to Target") : t("✓ Kopierad till Källa", "✓ Copied to Source"),
        ),
        el(
          "p",
          { className: "tyst" },
          t("Uppgifterna visar läget före kopieringen.", "The details show the state before the copying."),
        ),
      );
      return;
    }
    if (rad.kategori === "lika") {
      kopiering.replaceChildren();
      return;
    }
    const nu = markerade().get(i) ?? null;
    const val = (text: string, till: Till | null, klass = "") => {
      const k = knapp(text, () => satt([i], till), klass);
      k.ariaPressed = String(till === nu);
      return k;
    };
    if (!valjsVersion(i)) {
      const till = rad.a ? "malet" : "kallan";
      kopiering.replaceChildren(
        el("span", {}, t("Kopiera", "Copy")),
        el(
          "div",
          { role: "group", ariaLabel: t("Kopiera", "Copy") },
          val(t("Låt vara", "Leave as is"), null),
          val(riktning(till), till, sidklass(rad.a !== null)),
        ),
      );
      return;
    }
    const anvand = (b: boolean) => {
      const till = b ? "kallan" : "malet";
      const text =
        nu === till
          ? t("✓ Den här versionen används", "✓ This version is used")
          : t("Använd den här versionen", "Use this version");
      const k = val(text, till, sidklass(b));
      k.ariaLabel = `${sidnamn(b)}: ${text}`;
      return k;
    };
    const [fran, dit] = [sidnamn(nu === "kallan"), sidnamn(nu !== "kallan")];
    kopiering.replaceChildren(
      anvand(false),
      val(t("Låt båda vara", "Leave both"), null),
      anvand(true),
      el(
        "p",
        { role: "status" },
        nu === null
          ? t("Inget kopieras.", "Nothing is copied.")
          : t(
              `Versionen i ${fran} kopieras till ${dit}. Filen i ${dit} ersätts och hamnar i papperskorgen.`,
              `The version in ${fran} is copied to ${dit}. The file in ${dit} is replaced and goes to the recycle bin.`,
            ),
      ),
    );
    if (nu === null) return;
    versionsmarken.forEach((plats, n) => {
      const anvands = (n === 1) === (nu === "kallan");
      plats.className = anvands ? "versionsmarke anvands" : "versionsmarke";
      plats.textContent = anvands ? t("Används", "Used") : t("Ersätts", "Replaced");
    });
  }

  /** Bara raderna som syns finns på sidan, så att även 100 000 går fort. */
  const synliga = new Map<number, HTMLElement>();
  function rita(): void {
    const topp = lista.scrollTop - 5 * RADHOJD;
    const botten = lista.scrollTop + lista.clientHeight + 5 * RADHOJD;
    let lag = 0;
    let hog = listrader.length;
    while (lag < hog) {
      const mitt = (lag + hog) >> 1;
      if (hojder[mitt + 1]! < topp) lag = mitt + 1;
      else hog = mitt;
    }
    const behall = new Set<number>();
    for (let n = lag; n < listrader.length && hojder[n]! < botten; n++) {
      behall.add(n);
      if (synliga.has(n)) continue;
      const rad = listrader[n]!;
      const element = typeof rad === "number" ? filrad(rad) : mapprad(rad);
      element.style.top = `${hojder[n]}px`;
      synliga.set(n, element);
      yta.append(element);
    }
    for (const [n, element] of synliga) {
      if (behall.has(n)) continue;
      element.remove();
      synliga.delete(n);
    }
  }

  function visaLista(borjaOm = true): void {
    ordna();
    hojder = [0];
    for (const rad of listrader) {
      hojder.push(hojder.at(-1)! + (typeof rad === "number" ? RADHOJD : MAPPHOJD));
    }
    synliga.clear();
    yta.replaceChildren();
    yta.style.height = `${hojder.at(-1)}px`;
    lista.replaceChildren(
      yta,
      ...(listrader.length === 0 ? [el("p", { className: "tyst" }, t("Inga filer att visa.", "No files to show."))] : []),
    );
    allaknapp.disabled = ordnade.length === 0;
    if (borjaOm) lista.scrollTop = 0;
    rita();
    if (!borjaOm || vald === null) return;
    // Numret i listan har ändrats, eller så syns filen inte längre.
    if (ordnade.includes(vald)) visaDetalj(vald);
    else visaOversikt();
  }

  function visaFilter(): void {
    const s = resultatet();
    const summor = new Map<Filter, number>([["alla", s?.rader.length ?? 0]]);
    if (!parval[par]!.lika) summor.set("lika", s?.ser_likadana_ut ?? 0);
    const oka = (vad: Filter) => summor.set(vad, (summor.get(vad) ?? 0) + 1);
    rader.forEach((rad, i) => {
      if (gjord(i)) return;
      oka(rad.mapp ? "mappar" : rad.kategori);
      if (rad.granska) oka("granska");
    });
    const antal = markerade().size;
    summor.set("markerade", antal);
    summor.set("kopierade", kopierade().size);
    summor.set("slangda", slangda().size);
    const rapport = parval[par]!.rapport;
    kopieraknapp.disabled = antal === 0;
    kopieraknapp.className = `rapport ${antal > 0 ? "viktig" : !rapport ? "" : rapport.filer.every(lyckades) ? "klar" : "delvis"}`;
    kopieraknapp.textContent =
      antal > 0 ? `${t("Kopiera", "Copy")} ${iOrd([...markerade().keys()])}` : rapport ? klartext(rapport) : t("Kopiera", "Copy");
    // Listan får inte bli stående på ett filter som inte längre går att se.
    if (filter !== "granska" && !summor.get(filter)) filter = "alla";
    allaknapp.hidden = ["kopierade", "slangda", "lika"].includes(filter);
    allaknapp.textContent =
      filter === "markerade"
        ? t("Avmarkera alla", "Unmark all")
        : t("Markera alla i listan", "Mark all in the list");
    [false, true].forEach((b, n) => {
      const nummer = sidrader(b);
      const alla = nummer.length > 0 && nummer.every((i) => markerade().has(i));
      const k = sidknappar[n]!;
      k.hidden = nummer.length === 0 || ["markerade", "kopierade", "slangda", "lika"].includes(filter);
      k.ariaPressed = String(alla);
      k.textContent = alla
        ? t(`✓ Allt i ${sidnamn(b)} är markerat`, `✓ All in ${sidnamn(b)} marked`)
        : t(`Markera allt i ${sidnamn(b)} (${tal(nummer.length)})`, `Mark all in ${sidnamn(b)} (${tal(nummer.length)})`);
    });
    const namn: [Filter, string][] = [
      ["granska", t("Att granska", "To review")],
      ...(Object.entries(kategorier) as [Kategori, string][]).filter(([vad]) => vad !== "lika"),
      ["mappar", t("Tomma mappar", "Empty folders")],
      ["alla", t("Alla som skiljer", "All that differ")],
      ["lika", kategorier.lika],
      ["markerade", t("Markerade för kopiering", "Marked for copying")],
      ["kopierade", t("✓ Kopierade", "✓ Copied")],
      ["slangda", t("✓ I papperskorgen", "✓ In the recycle bin")],
    ];
    filterknappar.replaceChildren(
      ...namn
        .filter(([vad]) => vad === "granska" || summor.get(vad))
        .map(([vad, text]) => {
          const k = knapp(`${text} `, () => {
            filter = vad;
            visaFilter();
            visaLista();
            if (vad === "lika") void laddaLika();
          });
          k.append(el("span", {}, tal(summor.get(vad) ?? 0)));
          k.ariaPressed = String(vad === filter);
          if (vad === "bara_pa_a") k.className = sidklass(false);
          if (vad === "bara_pa_b") k.className = sidklass(true);
          return k;
        }),
    );
  }

  /** Det som jämförelsen av paret gav, om den blev klar. */
  function resultatet(): Sammanfattning | null {
    const utfall = svar[par]!.utfall;
    return typeof utfall === "object" && "klar" in utfall ? utfall.klar : null;
  }

  /** Hämtar filerna som ser likadana ut. Det görs först när de ska visas. */
  async function laddaLika(): Promise<void> {
    const [nummer, val] = [par, parval[par]!];
    if (val.lika) return;
    lista.replaceChildren(el("p", { className: "tyst" }, t("Läser listan", "Reading the list")));
    try {
      const filer = (await hamtaLika(nummer)).map(likarad);
      val.lika ??= filer;
    } catch (fel) {
      visaMeddelande(feltext(fel), true);
    }
    if (par !== nummer) return;
    rader = allaRader(svar[par]!, val);
    visaFilter();
    if (filter === "lika") visaLista();
  }

  /** Kopierade filer och alla filer i rapporten, utan dem som är ångrade. */
  function antalKvar(rapport: Kopieringsrapport): [klara: number, alla: number] {
    const angrade = rapport.angrade.length;
    return [rapport.filer.filter(lyckades).length - angrade, rapport.filer.length - angrade];
  }

  const iRapporten = (rapport: Kopieringsrapport) =>
    innehall(rapport.filer.filter((_, nr) => !rapport.angrade.includes(nr)));

  function klartext(rapport: Kopieringsrapport): string {
    const [klara, alla] = antalKvar(rapport);
    return klara === alla
      ? t(`✓ Klar, ${iRapporten(rapport)} ${alla === 1 ? "kopierad" : "kopierade"}`, `✓ Done, ${iRapporten(rapport)} copied`)
      : t(`${tal(klara)} av ${iRapporten(rapport)} kopierade`, `${tal(klara)} of ${iRapporten(rapport)} copied`);
  }

  /** Säger tydligt att kopieringen är gjord, överst i resultatet. */
  function visaKopierat(): void {
    const rapport = parval[par]!.rapport;
    kopierat.hidden = rapport === null;
    if (!rapport) return;
    const [rubrik, allt] = rapportrubrik(rapport);
    const [klara, alla] = antalKvar(rapport);
    kopierat.classList.toggle("ofullstandig", !allt);
    kopierat.replaceChildren(
      el(
        "div",
        {},
        el("p", {}, el("b", {}, allt ? t("✓ Kopieringen är klar", "✓ The copying is done") : rubrik)),
        el(
          "p",
          {},
          t(
            `${allt ? "" : `${tal(klara)} av `}${iRapporten(rapport)} kopierade och verifierade ${klockslag(rapport.tid)}. Översikten visar läget före kopieringen.`,
            `${allt ? "" : `${tal(klara)} of `}${iRapporten(rapport)} copied and verified ${klockslag(rapport.tid)}. The overview shows the state before the copying.`,
          ),
        ),
      ),
      knapp(t("Visa rapport", "Show report"), () => fonster.visaRapport(rapport)),
      knapp(t("Jämför igen", "Compare again"), fonster.jamforIgen),
    );
  }

  /** Filer som var borta när mapparna jämfördes finns inte i listan. */
  function visaInaktuellt(): void {
    const n = parval[par]!.inaktuella;
    inaktuellt.hidden = n === 0;
    inaktuellt.replaceChildren(
      el(
        "div",
        {},
        el("p", {}, el("b", {}, t(`${antalFiler(n)} har ändrats sedan jämförelsen`, `${antalFiler(n)} changed since the comparison`))),
        el(
          "p",
          {},
          t(
            "De är återställda eller ångrade, så siffrorna här stämmer inte längre.",
            "They were restored or undone, so the numbers here are no longer right.",
          ),
        ),
      ),
      knapp(t("Jämför igen", "Compare again"), fonster.jamforIgen),
    );
  }

  function visaOversikt(): void {
    avbrytLasning();
    vald = null;
    markera();
    detalj.replaceChildren(byggOversikt(profil.par[par]!, svar[par]!));
    detalj.scrollTop = 0;
  }

  function markera(): void {
    oversiktsknapp.hidden = vald === null;
    for (const element of synliga.values()) {
      if (element.role === "option") element.ariaSelected = String(element.id === `rad${vald}`);
    }
    if (vald === null) lista.removeAttribute("aria-activedescendant");
    else lista.setAttribute("aria-activedescendant", `rad${vald}`);
  }

  function valj(i: number): void {
    vald = i;
    let n = listrader.indexOf(i);
    if (n < 0) {
      // Raden ligger i en hopfälld mapp.
      vik(dela(fil(rader[i]!).sokvag)[0], true);
      visaLista(false);
      n = listrader.indexOf(i);
    }
    const [topp, botten] = [hojder[n]!, hojder[n + 1]!];
    if (topp < lista.scrollTop) lista.scrollTop = topp;
    else if (botten > lista.scrollTop + lista.clientHeight) {
      lista.scrollTop = botten - lista.clientHeight;
    }
    rita();
    markera();
    visaDetalj(i);
  }

  function stega(steg: number): void {
    const nu = vald === null ? -1 : ordnade.indexOf(vald);
    const nasta = ordnade[nu < 0 ? 0 : nu + steg];
    if (nasta !== undefined) valj(nasta);
  }

  const sidnamn = (b: boolean) => (b ? t("Mål", "Target") : t("Källa", "Source"));

  /** `visad` anropas när bilden är ritad. */
  function sida(i: number, b: boolean, visad: (duk: HTMLCanvasElement) => void): HTMLElement {
    const marke = versionsmarken[b ? 1 : 0];
    const version = b ? rader[i]!.b : rader[i]!.a;
    const plats = { par, rad: i, b };
    const visa = knapp(
      t("Visa i Utforskaren", "Show in File Explorer"),
      () => {
        visaIUtforskaren(plats, false).then(
          () => visaMeddelande(""),
          (fel: unknown) => visaMeddelande(feltext(fel), true),
        );
      },
      "lank",
    );
    const ruta = el(
      "div",
      { className: `sida ${sidklass(b)}` },
      el("div", { className: "sidhuvud" }, el("h4", {}, sidnamn(b)), visa),
    );
    const sidan = b ? "malet" : "kallan";
    if (kanSlangas(i, sidan)) {
      visa.after(
        knapp(t("Till papperskorgen", "To the recycle bin"), () => void slang([i], "", sidan), "lank"),
      );
    }
    if (version?.bild) {
      ruta.append(...storBild(version, plats, false, [marke], visad));
    } else {
      ruta.firstElementChild!.firstElementChild!.after(marke);
    }
    return ruta;
  }

  function besked(rad: Rad): HTMLElement {
    return el(
      "div",
      { className: `besked ${rad.bast ? "bra" : rad.granska ? "olika" : ""}` },
      el("p", {}, el("b", {}, rad.vad ? tt(rad.vad) : kategorier[rad.kategori])),
      ...(rad.mapp
        ? [
            el(
              "p",
              {},
              t(
                "Mappen har inga filer som jämförs. Kopieras den skapas en likadan mapp på den andra sidan.",
                "The folder has no files that are compared. Copying it creates the same folder on the other side.",
              ),
            ),
          ]
        : []),
      ...(rad.kategori === "lika"
        ? [
            el(
              "p",
              {},
              rad.a?.andrad === rad.b?.andrad
                ? t(
                    "Samma namn, storlek och ändringstid. Innehållet har inte lästs.",
                    "Same name, size and modified time. The content has not been read.",
                  )
                : t(
                    "Samma namn och storlek. Ändringstiden skiljer högst två sekunder, vilket är vanligt mellan två diskar. Innehållet har inte lästs.",
                    "Same name and size. The modified time differs by at most two seconds, which is common between two drives. The content has not been read.",
                  ),
            ),
          ]
        : []),
      ...rad.varningar.map((v) => el("p", {}, tt(v))),
      ...(rad.forslag ? [el("p", { className: "forslag" }, tt(rad.forslag))] : []),
    );
  }

  function visaDetalj(i: number): void {
    const rad = rader[i]!;
    const nummer = ordnade.indexOf(i);
    const bakat = knapp("", () => stega(-1), "bakat");
    const framat = knapp("", () => stega(1), "framat");
    bakat.ariaLabel = t("Föregående", "Previous");
    framat.ariaLabel = t("Nästa", "Next");
    bakat.disabled = nummer <= 0;
    framat.disabled = nummer >= ordnade.length - 1;

    const finns = sidor(rad);
    // Innehållet är redan läst och lika när bara datumen skiljer.
    const jamfors = finns.length === 2 && rad.a!.bild && rad.b!.bild && !["datum", "lika"].includes(rad.kategori) && !gjord(i);
    const skillnad = new Skillnadsvy(grundrader(rad, true), finns, jamfors);
    const valet = valjsVersion(i);
    visaKopiering(i);
    detalj.replaceChildren(
      el(
        "div",
        { className: "rad" },
        el("h3", {}, dela(fil(rad).sokvag)[1]),
        el(
          "span",
          { className: "tyst" },
          `${tal(nummer + 1)} ${t("av", "of")} ${tal(ordnade.length)}`,
        ),
        bakat,
        framat,
      ),
      ...(gjord(i) ? [] : [besked(rad)]),
      ...(valet ? [] : [kopiering]),
      el(
        "div",
        { className: finns.length === 1 ? "sidor en" : "sidor" },
        ...finns.map((b) => sida(i, b, (duk) => skillnad.ritad(duk))),
      ),
      ...(valet ? [kopiering] : []),
      skillnad.beskrivning,
      skillnad.tabell,
    );
    detalj.scrollTop = 0;
    // Filerna är inte längre desamma som när de jämfördes, och en mapp har inget
    // att läsa.
    if (gjord(i) || rad.mapp) {
      avbrytLasning();
      return;
    }
    skillnad.las(par, i);
  }

  function visaParet(nytt: number): void {
    par = nytt;
    const klar = resultatet();
    rader = allaRader(svar[par]!, parval[par]!);
    const granska = fonster.start ? 0 : rader.filter((rad) => rad.granska).length;
    sammanfattning.textContent = klar
      ? ""
      : t("Mapparna jämfördes inte", "The folders were not compared");
    // Finns inget att granska är det bättre att visa det som finns.
    filter = granska > 0 ? "granska" : "alla";
    vald = null;
    oppnade.clear();
    stangda.clear();
    sok.value = "";
    const typer = [...new Set(rader.map(filtyp))].filter((typ) => typ !== "").sort();
    typval.replaceChildren(
      el("option", { value: "" }, t("Alla filtyper", "All file types")),
      ...typer.map((typ) => el("option", { value: typ }, typ)),
    );
    visaKopierat();
    visaInaktuellt();
    visaFilter();
    visaLista();
    visaOversikt();
  }

  async function sparaRapport(): Promise<void> {
    const format = await alternativ(
      t("Vilken sorts rapport vill du spara?", "What kind of report do you want to save?"),
      [
        [t("HTML, för att läsa", "HTML, for reading"), "html"],
        [t("CSV, för Excel", "CSV, for Excel"), "csv"],
      ],
    );
    if (!format) return;
    const mapp = await valjMappIRuta(t("Spara rapporten i", "Save the report in"));
    if (!mapp) return;
    try {
      const fil = await exportera(mapp.sokvag, format, sprak());
      visaMeddelande(t("Rapporten är sparad: ", "The report is saved: ") + fil);
    } catch (fel) {
      visaMeddelande(feltext(fel), true);
    }
  }

  /** Visar vad som ska kopieras. Inget kopieras förrän användaren säger till där. */
  async function oppnaKopieringen(): Promise<void> {
    const [nu, mappar] = [par, profil.par[par]!];
    visaMeddelande("");
    try {
      const tillatet = await kopieringsval(mappar);
      if (tillatet.hinder) {
        visaMeddelande(tt(tillatet.hinder), true);
        return;
      }
      if (!alltTillatet(tillatet) && !(await fragaOmTillat(mappar))) return;
    } catch (fel) {
      visaMeddelande(feltext(fel), true);
      return;
    }
    fonster.kopiera({
      par: nu,
      mappar,
      rader,
      val: markerade(),
      klar(rapport, nummer) {
        const val = parval[nu]!;
        nummer.forEach((i, nr) => {
          if (!lyckades(rapport.filer[nr]!)) return;
          val.kopierade.set(i, val.markerade.get(i)!);
          val.markerade.delete(i);
        });
        val.rapport = rapport;
        val.kopieringar.set(rapport.tid, nummer);
        ritaOm();
      },
    });
  }

  let vantar = 0;
  sok.addEventListener("input", () => {
    clearTimeout(vantar);
    vantar = setTimeout(() => {
      stangda.clear();
      visaLista();
    }, 150);
  });
  typval.addEventListener("change", () => visaLista());
  ordning.addEventListener("change", () => visaLista());
  parlista.addEventListener("change", () => visaParet(Number(parlista.value)));
  lista.addEventListener("scroll", rita);
  new ResizeObserver(rita).observe(lista);
  plats.onkeydown = (handelse) => {
    const steg = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[handelse.key];
    const i = handelse.target;
    if (!steg || i instanceof HTMLInputElement || i instanceof HTMLSelectElement) return;
    if (i instanceof Element && i.closest("dialog")) return;
    handelse.preventDefault();
    stega(steg);
    lista.focus();
  };

  plats.replaceChildren(
    el(
      "nav",
      {},
      knapp(fonster.start?.tillbaka ?? t("Till mapparna", "Back to folders"), fonster.tillbaka, "bakat"),
      el("h1", {}, profil.namn || t("Resultat", "Result")),
      parlista,
      sammanfattning,
      filterknappar,
      oversiktsknapp,
      korgknapp,
      el("span", { className: "luft" }),
      meddelande,
      kopieraknapp,
      knapp(t("Spara rapport", "Save report"), () => void sparaRapport(), "rapport"),
    ),
    el("div", { className: "lagesrad" }, kopierat, inaktuellt),
    el(
      "div",
      { className: "yta" },
      el(
        "div",
        { className: "listyta" },
        el("div", { className: "sokrad" }, sok, typval, ordning, ...sidknappar, allaknapp),
        lista,
      ),
      byggAvdelare(),
      detalj,
    ),
  );
  const { start } = fonster;
  parlista.value = String(start?.par ?? 0);
  visaParet(start?.par ?? 0);
  if (start) {
    const i = rader.findIndex((rad) => [rad.a, rad.b].some((version) => version?.sokvag === start.sokvag));
    if (i >= 0) valj(i);
    else visaMeddelande(t("Filen skiljer inte längre.", "The file no longer differs."));
  }
  return {
    // En ångrad kopiering skiljer igen, precis som före kopieringen.
    angrat(angring, kopiering) {
      for (const [n, val] of parval.entries()) {
        const nummer = val.kopieringar.get(kopiering.tid);
        // Kopieringen gjordes före den här jämförelsen.
        const { a, b } = profil.par[n]!;
        if (!nummer && sammaMapp(a.sokvag, angring.kalla) && sammaMapp(b.sokvag, angring.mal)) {
          val.inaktuella += angring.filer.filter(lyckades).length;
        }
        for (const nr of nummer ? kopiering.angrade : []) {
          val.kopierade.delete(nummer![nr]!);
        }
        if (val.rapport?.tid === kopiering.tid) {
          val.rapport = kopiering.angrade.length === kopiering.filer.length ? null : kopiering;
        }
      }
      ritaOm();
    },
    aterstallt(rapport) {
      if (rapport.slag !== "aterstallning") return;
      const platser = new Set(rapport.filer.filter(lyckades).map((fil) => `${fil.till}|${fil.sokvag}`));
      profil.par.forEach((p, n) => {
        if (!sammaMapp(p.a.sokvag, rapport.kalla) || !sammaMapp(p.b.sokvag, rapport.mal)) return;
        const val = parval[n]!;
        const raderna = allaRader(svar[n]!, val);
        const tillbaka = (i: number, till: Till) =>
          platser.has(`${till}|${(till === "malet" ? raderna[i]!.b : raderna[i]!.a)?.sokvag}`);
        const kanda = new Set<string>();
        for (const [i, korg] of val.slangda) {
          for (const till of ["kallan", "malet"] as const) {
            if ((korg === till || korg === "bada") && tillbaka(i, till)) {
              kanda.add(`${till}|${(till === "malet" ? raderna[i]!.b : raderna[i]!.a)!.sokvag}`);
            }
          }
          const kvar = (["kallan", "malet"] as const).filter(
            (till) => (korg === till || korg === "bada") && !tillbaka(i, till),
          );
          if (kvar.length === 0) val.slangda.delete(i);
          else if (kvar.length === 1) val.slangda.set(i, kvar[0]!);
        }
        // Den gamla filen ligger på platsen igen, så filerna skiljer som förut.
        for (const [i, till] of val.kopierade) {
          if (!tillbaka(i, till)) continue;
          kanda.add(`${till}|${(till === "malet" ? raderna[i]!.b : raderna[i]!.a)!.sokvag}`);
          val.kopierade.delete(i);
        }
        val.inaktuella += platser.size - kanda.size;
      });
      ritaOm();
    },
  };
}
