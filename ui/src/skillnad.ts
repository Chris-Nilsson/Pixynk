// Uppgifterna under bilderna, och texten om vad som skiljer mellan dem.

import { beskrivSkillnad, bilduppgifter, type Beskrivning, type Rad, type Uppgift, type Version } from "./api.js";
import { el, knapp } from "./dom.js";
import { storlek } from "./resultat.js";
import { feltext, t, tt } from "./sprak.js";

/** En rad i tabellen: namnet, källan och målet. */
interface Tabellrad {
  namn: string;
  a: string | null;
  b: string | null;
  kamera: boolean;
}

interface Last {
  uppgifter: Uppgift[] | null;
  beskrivning: Beskrivning | null;
}

/** Så länge en fil ska ha varit vald innan bilderna läses. */
const VANTA = 250;

const lasta = new Map<string, Last>();
let senaste = 0;
let klocka = 0;
/** En fil läses i taget, eftersom stora bilder tar mycket minne. */
let ko: Promise<void> = Promise.resolve();

/** Det som är känt om filerna redan när de är jämförda. */
export function grundrader(rad: Rad, medPlats: boolean): Tabellrad[] {
  const grund: [string, (v: Version) => string | null][] = [
    [t("Plats", "Location"), (v) => (medPlats ? v.sokvag : null)],
    [t("Fotodatum", "Date taken"), (v) => v.fotodatum && tt(v.fotodatum)],
    [t("Ändrad", "Modified"), (v) => v.andrad],
    [t("Storlek", "Size"), (v) => (v.storlek === null ? null : storlek(v.storlek))],
    [t("Mått", "Dimensions"), (v) => v.matt],
    [t("Kamera", "Camera"), (v) => v.kamera],
  ];
  return grund.map(([namn, las]) => ({ namn, a: rad.a && las(rad.a), b: rad.b && las(rad.b), kamera: false }));
}

const uppgiftsrader = (uppgifter: Uppgift[]) =>
  uppgifter.map(({ namn, a, b, kamera }): Tabellrad => ({ namn: tt(namn), a: a && tt(a), b: b && tt(b), kamera }));

/**
 * Tabellen och texten om vad som skiljer. De fylls i när filerna är lästa, och
 * då ringas ställena in i bilderna.
 */
export class Skillnadsvy {
  readonly tabell: HTMLElement;
  readonly beskrivning = el("div", { className: "beskrivning" });
  private readonly bilder: HTMLCanvasElement[] = [];
  private stallen: Beskrivning["stallen"] = [];
  private visaRingar = false;

  constructor(
    private readonly grund: Tabellrad[],
    private readonly sidor: boolean[],
    private readonly jamfor: boolean,
  ) {
    this.tabell = el("div", {}, ...byggTabell(grund, sidor));
    if (jamfor) this.beskrivning.append(el("p", { className: "tyst" }, t("Jämför bilderna", "Comparing the pictures")));
  }

  /** En bild är ritad. */
  ritad(duk: HTMLCanvasElement): void {
    this.bilder.push(duk);
    this.ringa();
  }

  /** `versioner` pekar ut filen när det gäller två versioner i en rapport. */
  las(par: number, rad: number, versioner = ""): void {
    lasSkillnad(
      par,
      rad,
      this.jamfor,
      (uppgifter) =>
        this.tabell.replaceChildren(...byggTabell([...this.grund, ...uppgiftsrader(uppgifter)], this.sidor)),
      (svar) => {
        if (typeof svar === "object") this.stallen = svar.stallen;
        this.beskrivning.replaceChildren(
          ...byggBeskrivning(svar, (visa) => {
            this.visaRingar = visa;
            this.ringa();
          }),
        );
      },
      versioner,
    );
  }

  private ringa(): void {
    for (const duk of this.bilder) {
      duk.parentElement?.querySelector(".ringar")?.remove();
      if (!this.visaRingar || duk.dataset["bild"] !== "ja") continue;
      const ringar = el("canvas", { className: "ringar" });
      ritaRingar(ringar, duk, this.stallen);
      duk.after(ringar);
    }
  }
}

/** Slutar läsa det som inte längre visas. */
export function avbrytLasning(): void {
  senaste++;
  clearTimeout(klocka);
}

/** Radnumren gäller bara ett resultat. Anropas när det byts. */
export function glomSkillnader(): void {
  avbrytLasning();
  lasta.clear();
}

/**
 * Läser uppgifterna, och jämför bilderna om `jamfor` är satt. Svaren kommer
 * bara om ingen annan fil har valts under tiden.
 */
function lasSkillnad(
  par: number,
  rad: number,
  jamfor: boolean,
  visaUppgifter: (uppgifter: Uppgift[]) => void,
  visaBeskrivning: (svar: Beskrivning | string) => void,
  versioner: string,
): void {
  avbrytLasning();
  const denna = senaste;
  const nyckel = `${versioner}/${par}/${rad}`;
  const last = lasta.get(nyckel) ?? { uppgifter: null, beskrivning: null };
  if (last.uppgifter) visaUppgifter(last.uppgifter);
  if (last.beskrivning) visaBeskrivning(last.beskrivning);
  if (last.uppgifter && (last.beskrivning || !jamfor)) return;

  const inaktuell = () => denna !== senaste;
  async function las(): Promise<void> {
    if (inaktuell()) return;
    // Går uppgifterna inte att läsa saknas de bara. Bilderna jämförs ändå.
    last.uppgifter ??= await bilduppgifter(par, rad, versioner !== "").catch(() => []);
    if (inaktuell()) return;
    lasta.set(nyckel, last);
    visaUppgifter(last.uppgifter);
    if (!jamfor) return;
    try {
      const svar = await beskrivSkillnad(par, rad, versioner !== "");
      if (inaktuell()) return;
      last.beskrivning = svar;
      visaBeskrivning(svar);
    } catch (fel) {
      if (!inaktuell()) visaBeskrivning(feltext(fel));
    }
  }
  klocka = setTimeout(() => (ko = ko.then(las)), VANTA);
}

/** Det som skiljer står överst. Kamerainställningar som är lika är hopfällda. */
function byggTabell(rader: Tabellrad[], sidor: boolean[]): HTMLElement[] {
  const skiljer = (rad: Tabellrad) => sidor.length === 2 && rad.a !== rad.b;
  const tabell = (visas: Tabellrad[]) =>
    el(
      "table",
      { className: "jamfor-tabell" },
      ...visas.map((rad) =>
        el(
          "tr",
          { className: skiljer(rad) ? "skiljer" : "" },
          el("th", { scope: "row" }, rad.namn),
          ...sidor.map((b) => el("td", {}, (b ? rad.b : rad.a) ?? "")),
        ),
      ),
    );
  const finns = rader.filter((rad) => rad.a !== null || rad.b !== null);
  const lika = finns.filter((rad) => !skiljer(rad));
  const kamera = lika.filter((rad) => rad.kamera);
  const delar: HTMLElement[] = [
    tabell([...finns.filter(skiljer), ...lika.filter((rad) => !rad.kamera)]),
  ];
  if (kamera.length > 0) {
    delar.push(
      el("details", {}, el("summary", {}, t("Kamerainställningar", "Camera settings")), tabell(kamera)),
    );
  }
  return delar;
}

/** Texten om vad som skiljer. `ringar` visar eller döljer ringarna i bilderna. */
function byggBeskrivning(svar: Beskrivning | string, ringar: (visa: boolean) => void): HTMLElement[] {
  if (typeof svar === "string") {
    return [
      el(
        "p",
        { className: "tyst" },
        t("Bilderna kunde inte jämföras: ", "The pictures could not be compared: ") + svar,
      ),
    ];
  }
  const texter = svar.rader.map(tt);
  if (texter.length === 0) return [];
  const delar: HTMLElement[] = [el("h4", {}, t("Vad som skiljer i bilderna", "What differs in the pictures"))];
  if (texter[0]!.endsWith(":")) delar.push(el("p", {}, texter.shift()!));
  delar.push(el("ul", {}, ...texter.map((text) => el("li", {}, text))));
  if (svar.stallen.length > 0) {
    let syns = true;
    const vaxla = knapp(t("Dölj ringarna", "Hide the circles"), () => {
      syns = !syns;
      ringar(syns);
      vaxla.textContent = syns ? t("Dölj ringarna", "Hide the circles") : t("Visa ringarna", "Show the circles");
    }, "lank");
    delar.push(vaxla);
    ringar(true);
  }
  return delar;
}

/** Ritar ringarna på en egen duk som ligger exakt över bilden. */
function ritaRingar(duk: HTMLCanvasElement, bild: HTMLCanvasElement, stallen: Beskrivning["stallen"]): void {
  duk.width = bild.width;
  duk.height = bild.height;
  const rita = duk.getContext("2d");
  if (!rita) return;
  // En ljus linje utanpå en mörk syns på alla motiv.
  const bredd = Math.max(2, duk.width / 250);
  for (const { x, y, r } of stallen) {
    for (const [farg, linje] of [["#0e2a4d", bredd * 2.2], ["#ffd23f", bredd]] as const) {
      rita.beginPath();
      rita.arc(x * duk.width, y * duk.height, r * duk.width, 0, 2 * Math.PI);
      rita.strokeStyle = farg;
      rita.lineWidth = linje;
      rita.stroke();
    }
  }
}
