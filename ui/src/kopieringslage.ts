// Vyn medan kopieringen pågår: hur långt den har kommit, vilken fil som
// kopieras eller verifieras just nu, och allt som är klart, mapp för mapp.

import type { Kopieringshandelse, Kopieringslage, Till } from "./api.js";
import { el } from "./dom.js";
import { dela, mapptext, radvis } from "./grupper.js";
import { sidklass, sidnamn } from "./kopieringsrapport.js";
import { storlek } from "./resultat.js";
import { antal, t, tal, tt } from "./sprak.js";

/** En fil i planen, i samma ordning som i den. */
export interface Planfil {
  sokvag: string;
  storlek: number;
  till: Till;
  ersatter: boolean;
  /** En tom mapp. Den skapas på ett ögonblick och räknas inte här. */
  mapp?: boolean;
}

/** Så många fel visas under tiden. Alla står i rapporten. */
const MAX_FEL = 5;
/** Så många nya rader läggs till direkt i en öppen mapp. */
const MAX_RADER = 200;
/** Tiden som hastigheten räknas på, i millisekunder. */
export const HASTIGHET = 5_000;
/** Tiden som återstående tid räknas på. Längre, så att den hoppar mindre. */
export const KVAR = 60_000;

const filer = (n: number) => antal(n, t("fil", "file"), t("filer", "files"));
const andel = (del: number, hela: number) => Math.min(del / Math.max(hela, 1), 1);

/** Byte per sekund, räknat på den senaste tiden. */
export class Takt {
  private matt: [tid: number, byte: number][] = [];

  mat(tid: number, byte: number): void {
    this.matt.push([tid, byte]);
    while (this.matt.length > 2 && this.matt[1]![0] <= tid - KVAR) this.matt.shift();
  }

  /** `null` tills det finns nog att räkna på. */
  under(langd: number): number | null {
    const sist = this.matt.at(-1);
    if (!sist) return null;
    const forst = this.matt.findLast(([tid]) => tid <= sist[0] - langd) ?? this.matt[0]!;
    const tid = sist[0] - forst[0];
    return tid < 1000 ? null : ((sist[1] - forst[1]) * 1000) / tid;
  }
}

export function kvartext(sekunder: number): string {
  if (sekunder < 60) return "< 1 min";
  const minuter = Math.ceil(sekunder / 60);
  if (minuter < 60) return t(`ca ${minuter} min`, `about ${minuter} min`);
  const [timmar, rest] = [Math.floor(minuter / 60), minuter % 60];
  return t(`ca ${timmar} tim ${rest} min`, `about ${timmar} h ${rest} min`);
}

/** De klara filerna i en mapp, med den senaste överst. */
class Mapplista {
  readonly element = el("details", { className: "mapp" });
  private readonly klara: Planfil[] = [];
  private readonly status = el("span");
  private readonly mangd = el("span", { className: "tyst" });
  private byte = 0;
  private rader: HTMLElement | null = null;
  /** Användaren har själv öppnat eller stängt mappen. */
  private rord = false;

  constructor(
    namn: string,
    till: Till,
    private readonly antal: number,
    private readonly klartext: (fil: Planfil) => string,
  ) {
    const rubrik = el(
      "summary",
      {},
      el("b", {}, mapptext(namn)),
      el("span", { className: `sidmarke ${sidklass(till)}` }, t("Till ", "To ") + sidnamn(till)),
      this.status,
      this.mangd,
    );
    rubrik.addEventListener("click", () => (this.rord = true));
    this.element.append(rubrik);
    this.element.addEventListener("toggle", () => this.fyll());
  }

  oppna(oppen: boolean): void {
    if (!this.rord) this.element.open = oppen;
  }

  lagg(nya: Planfil[]): void {
    this.klara.push(...nya);
    this.byte += nya.reduce((summa, fil) => summa + fil.storlek, 0);
    const allt = this.klara.length >= this.antal;
    this.status.className = allt ? "ok" : "tyst";
    this.status.textContent =
      (allt ? "✓ " : "") +
      t(`${tal(this.klara.length)} av ${filer(this.antal)}`, `${tal(this.klara.length)} of ${filer(this.antal)}`);
    this.mangd.textContent = storlek(this.byte);
    if (!this.rader) return;
    if (nya.length > MAX_RADER) this.byggOm();
    else this.rader.prepend(...nya.map((fil) => this.rad(fil)).reverse());
  }

  /** Raderna finns bara medan mappen är öppen. */
  private fyll(): void {
    if (this.element.open && !this.rader) this.byggOm();
    else if (!this.element.open) this.tom();
  }

  private tom(): void {
    while (this.element.children.length > 1) this.element.lastElementChild!.remove();
    this.rader = null;
  }

  private byggOm(): void {
    this.tom();
    const [lista, fler] = radvis(this.klara.toReversed(), (fil) => this.rad(fil));
    this.element.append(lista!, fler!);
    this.rader = lista!;
  }

  private rad(planfil: Planfil): HTMLElement {
    return el(
      "li",
      {},
      el("p", {}, el("span", { className: "ok" }, "✓ "), dela(planfil.sokvag)[1]),
      el("span", { className: "tyst" }, this.klartext(planfil)),
      el("span", { className: "tyst mangd" }, storlek(planfil.storlek)),
    );
  }
}

/** Allt som är klart i ett av stegen, med den senaste mappen överst. */
class Klarlista {
  readonly element = el("div", { className: "klarlista" });
  private readonly mappar = new Map<string, Mapplista>();
  private overst: Mapplista | null = null;

  constructor(
    private readonly plan: Planfil[],
    private readonly antal: ReadonlyMap<string, number>,
    private readonly klartext: (fil: Planfil) => string,
  ) {}

  lagg(nummer: number[]): void {
    const nya = new Map<string, Planfil[]>();
    for (const nr of nummer) {
      const planfil = this.plan[nr];
      if (!planfil) continue;
      const nyckel = mappnyckel(planfil);
      // Mappen som fick en fil sist ska hamna sist här, och därmed överst.
      const redan = nya.get(nyckel) ?? [];
      nya.delete(nyckel);
      nya.set(nyckel, [...redan, planfil]);
    }
    for (const [nyckel, har] of nya) {
      let mapp = this.mappar.get(nyckel);
      if (!mapp) {
        const { sokvag, till } = har[0]!;
        mapp = new Mapplista(dela(sokvag)[0], till, this.antal.get(nyckel) ?? 0, this.klartext);
        this.mappar.set(nyckel, mapp);
      }
      mapp.lagg(har);
      if (mapp === this.overst) continue;
      this.overst?.oppna(false);
      this.element.prepend(mapp.element);
      this.overst = mapp;
    }
    this.overst?.oppna(true);
  }
}

const mappnyckel = ({ sokvag, till }: Planfil) => `${till}|${dela(sokvag)[0]}`;

export class Kopieringsvy {
  readonly element = el("div", { className: "lage" });
  /** Antalet händelser som är visade. */
  sedda = 0;
  private readonly byte: number;
  private readonly filer: number;
  private readonly mappar = new Map<string, number>();
  private verifierar = false;
  private klara = 0;
  /** Numren på filerna som är klara i det här steget. */
  private fardiga = new Set<number>();
  private takt = new Takt();
  private lista: Klarlista;
  private antalFel = 0;

  private readonly steg = el("ol", { className: "steg" });
  private readonly stapel = el("progress", { max: 1, value: 0 });
  private readonly siffror: [varde: HTMLElement, text: HTMLElement][] = [0, 1, 2, 3].map(() => [
    el("b"),
    el("span"),
  ]);
  private readonly nu = el("section", { className: "just-nu", hidden: true });
  private readonly rubrik = el("h2");
  private readonly fel = el("section", { className: "del misslyckade", hidden: true });
  private readonly felrubrik = el("h3");
  private readonly fellista = el("ul", { className: "filer" });
  private readonly stangning = el(
    "p",
    { className: "varning", role: "alert", hidden: true },
    t(
      "Fönstret kan stängas när kopieringen är klar, pausad eller stoppad.",
      "The window can be closed when the copying has finished, been paused or stopped.",
    ),
  );
  private readonly slutar = el("p", { role: "status", hidden: true });

  constructor(private readonly plan: Planfil[]) {
    this.byte = plan.reduce((summa, fil) => summa + fil.storlek, 0);
    this.filer = plan.filter((fil) => !fil.mapp).length;
    for (const planfil of plan) {
      const nyckel = mappnyckel(planfil);
      this.mappar.set(nyckel, (this.mappar.get(nyckel) ?? 0) + 1);
    }
    this.lista = this.nyLista();
    this.fel.append(this.felrubrik, this.fellista);
    this.element.append(
      this.steg,
      this.stapel,
      el(
        "div",
        { className: "siffror" },
        ...this.siffror.map(([varde, text]) => el("div", { className: "siffra" }, varde, text)),
      ),
      this.stangning,
      this.slutar,
      this.nu,
      this.rubrik,
      this.fel,
      this.lista.element,
    );
    this.ritaSteg();
    this.ritaSiffror(0);
  }

  /** Användaren har tryckt på Pausa eller Stoppa. */
  avbryt(pausa: boolean): void {
    this.slutar.hidden = false;
    this.slutar.textContent = pausa
      ? t("Pausar. Det som är klart finns kvar.", "Pausing. What is done is kept.")
      : t("Stoppar. Det som är klart finns kvar.", "Stopping. What is done is kept.");
  }

  visa(lage: Kopieringslage): void {
    this.sedda += lage.handelser.length;
    this.stangning.hidden = !lage.vill_stanga;
    this.lagg(lage.handelser.filter((h) => !("verifierad" in h)));
    if (lage.verifierar && !this.verifierar) this.borjaVerifiera();
    this.lagg(lage.handelser.filter((h) => "verifierad" in h));
    this.takt.mat(performance.now(), lage.byte);
    this.ritaSiffror(lage.byte);
    this.ritaFil(lage.fil);
  }

  private nyLista(): Klarlista {
    const { verifierar } = this;
    return new Klarlista(this.plan, this.mappar, ({ ersatter }) => {
      if (verifierar) return t("Kopierad och verifierad", "Copied and verified");
      return ersatter ? t("Kopierad, ersatte en fil", "Copied, replaced a file") : t("Kopierad", "Copied");
    });
  }

  /** Listan börjar om, så att den bara visar det som är verifierat. */
  private borjaVerifiera(): void {
    this.verifierar = true;
    this.klara = 0;
    this.fardiga = new Set();
    this.antalFel = 0;
    this.takt = new Takt();
    this.fel.hidden = true;
    this.fellista.replaceChildren();
    const lista = this.nyLista();
    this.lista.element.replaceWith(lista.element);
    this.lista = lista;
    // Under verifieringen räcker fältet överst. Listan visas bara under kopieringen.
    this.lista.element.hidden = true;
    this.rubrik.hidden = true;
    this.ritaSteg();
  }

  private lagg(handelser: Kopieringshandelse[]): void {
    const nya: number[] = [];
    for (const handelse of handelser) {
      if ("kopierad" in handelse) nya.push(handelse.kopierad);
      else if ("fel" in handelse) this.laggFel(handelse.fel);
      else {
        const { nr, fel } = handelse.verifierad;
        const mapp = this.plan[nr]?.mapp;
        if (!mapp) this.klara++;
        this.fardiga.add(nr);
        if (fel) this.laggFel(`${this.plan[nr]?.sokvag}: ${tt(fel)}`);
        else if (!mapp) nya.push(nr);
      }
    }
    if (!this.verifierar) this.klara += nya.length;
    for (const nr of nya) this.fardiga.add(nr);
    if (nya.length > 0 && !this.verifierar) this.lista.lagg(nya);
  }

  private laggFel(text: string): void {
    this.antalFel++;
    this.fel.hidden = false;
    if (this.antalFel <= MAX_FEL) this.fellista.append(el("li", {}, el("p", {}, text)));
    const mer = this.antalFel > MAX_FEL ? t(" Alla står i rapporten.", " All of them are in the report.") : "";
    this.felrubrik.textContent =
      (this.verifierar
        ? antal(this.antalFel, t("fil är inte kopierad.", "file was not copied."), t("filer är inte kopierade.", "files were not copied."))
        : antal(this.antalFel, t("fel under kopieringen.", "error while copying."), t("fel under kopieringen.", "errors while copying."))) + mer;
  }

  private ritaSteg(): void {
    const kopierat = (this.verifierar ? "✓ " : "1. ") + t("Kopierar", "Copying");
    const steg = [kopierat, `2. ${t("Verifierar kopiorna", "Verifying the copies")}`];
    const nu = this.verifierar ? 1 : 0;
    this.steg.replaceChildren(
      ...steg.map((text, i) => {
        const rad = el("li", { className: i < nu ? "ok" : "" }, text);
        if (i === nu) rad.ariaCurrent = "step";
        return rad;
      }),
    );
    this.rubrik.textContent = this.verifierar
      ? t("Verifierat hittills", "Verified so far")
      : t("Kopierat hittills", "Copied so far");
  }

  private ritaSiffror(byte: number): void {
    this.stapel.value = this.byte > 0 ? andel(byte, this.byte) : andel(this.klara, this.filer);
    const [fart, snitt] = [this.takt.under(HASTIGHET), this.takt.under(KVAR)];
    const kvar = snitt ? kvartext(Math.max(this.byte - byte, 0) / snitt) : "–";
    const texter: [string, string][] = [
      [storlek(byte), t(`av ${storlek(this.byte)}`, `of ${storlek(this.byte)}`)],
      [tal(this.klara), t(`av ${filer(this.filer)}`, `of ${filer(this.filer)}`)],
      [fart === null ? "–" : `${storlek(fart)}/s`, t("hastighet just nu", "current speed")],
      [
        kvar,
        this.verifierar ? t("kvar av verifieringen", "left of the verification") : t("kvar av kopieringen", "left of the copying"),
      ],
    ];
    for (const [i, [varde, text]] of texter.entries()) {
      this.siffror[i]![0].textContent = varde;
      this.siffror[i]![1].textContent = text;
    }
  }

  private ritaFil(nu: Kopieringslage["fil"]): void {
    const planfil = nu && this.plan[nu[0]];
    this.nu.hidden = !planfil || !!planfil.mapp;
    if (!planfil || planfil.mapp) return;
    const [mapp, namn] = dela(planfil.sokvag);
    const mot = sidnamn(planfil.till);
    const fran = sidnamn(planfil.till === "malet" ? "kallan" : "malet");
    const hela = planfil.storlek;
    // Rclone nämner en liten fil först när den redan är klar.
    const klar = this.fardiga.has(nu[0]);
    const byte = klar ? hela : nu[1];
    this.nu.replaceChildren(
      el(
        "p",
        { className: "tyst" },
        klar
          ? this.verifierar
            ? t(`Senast verifierad: kopian i ${mot}`, `Last verified: the copy in ${mot}`)
            : t(`Senast kopierad, från ${fran} till ${mot}`, `Last copied, from ${fran} to ${mot}`)
          : this.verifierar
            ? t(`Verifieras just nu: kopian i ${mot} mot originalet i ${fran}`, `Verifying now: the copy in ${mot} against the original in ${fran}`)
            : t(`Kopieras just nu, från ${fran} till ${mot}`, `Copying now, from ${fran} to ${mot}`),
      ),
      el(
        "p",
        { className: "filen" },
        el("b", {}, namn),
        el("span", {}, t(`${storlek(byte)} av ${storlek(hela)}`, `${storlek(byte)} of ${storlek(hela)}`)),
      ),
      el("p", { className: "tyst" }, mapptext(mapp)),
      el("progress", { max: 1, value: andel(byte, hela) }),
    );
  }
}
