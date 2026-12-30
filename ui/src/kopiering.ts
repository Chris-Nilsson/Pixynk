// Kopieringen: se vad som ska göras, hoppa över det som inte ska med, kopiera
// och läs rapporten. Inget kopieras förrän användaren säger till här.

import { innehall, ram } from "./andring.js";
import * as api from "./api.js";
import type { Kopierat, Kopieringsrapport, Mappar, Rad, Till } from "./api.js";
import { el, knapp } from "./dom.js";
import { dela, gruppera, mapptext, radvis, utfallbar } from "./grupper.js";
import { foljJamforelsen } from "./jamforelse.js";
import { Kopieringsvy, type Planfil } from "./kopieringslage.js";
import { sidklass, sidnamn } from "./kopieringsrapport.js";
import { visaKorning, visaRapport, type Andrat } from "./rapporter.js";
import { storlek } from "./resultat.js";
import { feltext, t, tal, tt } from "./sprak.js";

/** Det som är markerat i resultatet för ett par mappar. */
export interface Uppdrag {
  par: number;
  mappar: Mappar;
  rader: Rad[];
  val: ReadonlyMap<number, Till>;
  /** Anropas när kopieringen är gjord, med raden för varje fil i rapporten. */
  klar(rapport: Kopieringsrapport, rader: number[]): void;
  /** Anropas när något i en rapport är ångrat, med den nya rapporten. */
  andrat: Andrat;
  tillbaka(): void;
  jamforIgen(): void;
}

const tillResultatet = (gor: () => void) => knapp(t("Till resultatet", "Back to the result"), gor, "bakat");

/** Vad som ska hända runt en kopiering. */
interface Runt {
  tillbaka: () => HTMLElement;
  /** Knapparna under rapporten. */
  knappar: () => HTMLElement[];
  andrat: Andrat;
}

/** Kör kopieringen som är förberedd och visar den. */
async function kor(plats: HTMLElement, plan: Planfil[]): Promise<Kopierat> {
  const vy = new Kopieringsvy(plan);
  const sluta = (pausa: boolean) => () => {
    for (const k of knappar) k.disabled = true;
    vy.avbryt(pausa);
    // Kopieringen kan vara så ny att den inte hör det första.
    stopp = setInterval(() => void api.avbrytKopiering(pausa), 100);
    void api.avbrytKopiering(pausa);
  };
  let stopp = 0;
  const knappar = [knapp(t("Pausa", "Pause"), sluta(true)), knapp(t("Stoppa", "Stop"), sluta(false))];
  ram(plats, "kopierar", t("Kopiera", "Copy"), null).append(vy.element);
  plats.querySelector("header")!.append(el("div", { className: "sluta" }, ...knappar));
  // En fråga i taget, så att ingen händelse visas två gånger.
  let fragar = false;
  const klocka = setInterval(() => {
    if (fragar) return;
    fragar = true;
    void api
      .kopieringslage(vy.sedda)
      .then((lage) => lage && vy.visa(lage))
      .finally(() => (fragar = false));
  }, 300);
  try {
    return await api.kopiera();
  } finally {
    clearInterval(klocka);
    clearInterval(stopp);
  }
}

/** Visar hur det gick, eller vad som är kvar om kopieringen är pausad. */
function visaSlutet(plats: HTMLElement, svar: Kopierat, rapport: Kopieringsrapport, runt: Runt): void {
  const { korning, pausad } = svar;
  if (korning === null) {
    visaRapport(plats, rapport, runt.tillbaka(), runt.knappar(), runt.andrat);
    return;
  }
  const knappar = pausad
    ? [knapp(t("Fortsätt", "Continue"), () => void fortsattKopiering(plats, korning, runt), "viktig")]
    : runt.knappar();
  void visaKorning(plats, korning, runt.tillbaka(), runt.andrat, knappar);
}

/** Jämför det som är kvar av en pausad kopiering, och kopierar det. */
export async function fortsattKopiering(plats: HTMLElement, id: string, runt: Runt): Promise<void> {
  const igenPausad = () =>
    ram(plats, "plan", t("Kopiera", "Copy"), runt.tillbaka()).append(
      el("p", {}, t("Kopieringen är pausad igen.", "The copying is paused again.")),
      el("div", { className: "knappar" }, knapp(t("Fortsätt", "Continue"), () => void fortsattKopiering(plats, id, runt), "viktig")),
    );
  const fel = (text: string) =>
    ram(plats, "fel", t("Kopiera", "Copy"), runt.tillbaka()).append(
      el("p", { className: "fel", role: "alert" }, text),
      el("p", {}, t("Kopieringen är fortfarande pausad.", "The copying is still paused.")),
      el("div", { className: "knappar" }, knapp(t("Försök igen", "Try again"), () => void fortsattKopiering(plats, id, runt))),
    );
  let pausad = false;
  try {
    const { plan, korning } = await foljJamforelsen(
      plats,
      t("Fortsätter kopieringen", "Continuing the copying"),
      t("Först verifieras filerna som kopierades före pausen. Sedan kopieras resten.", "First the files copied before the pause are verified. Then the rest is copied."),
      () => api.fortsattKopiering(id),
      { namn: t("Pausa", "Pause"), tryckt: () => (pausad = true) },
    );
    if (plan.length === 0) {
      await visaKorning(plats, korning, runt.tillbaka(), runt.andrat, runt.knappar());
      return;
    }
    const svar = await kor(
      plats,
      plan.map(({ sokvag, till, fil, ersatter, mapp }) => ({ sokvag, till, mapp, storlek: fil.storlek, ersatter: ersatter !== null })),
    );
    if ("klar" in svar.svar) visaSlutet(plats, svar, svar.svar.klar, runt);
    else fel(svar.svar.stoppad.map((h) => (h.sokvag === null ? "" : `${h.sokvag}: `) + tt(h.orsak)).slice(0, 5).join(". "));
  } catch (orsak) {
    if (pausad) igenPausad();
    else fel(feltext(orsak));
  }
}

export function visaKopiering(plats: HTMLElement, uppdrag: Uppdrag): void {
  const { rader, mappar } = uppdrag;
  const val = new Map(uppdrag.val);
  const hoppade = new Map<number, Till>();
  const oppna = new Set<string>();

  const version = (i: number) => (val.get(i) ?? hoppade.get(i)) === "malet" ? rader[i]!.a! : rader[i]!.b!;
  const ersatter = (i: number) => rader[i]!.a !== null && rader[i]!.b !== null;
  const antal = (nummer: Iterable<number>) => innehall([...nummer].map((i) => rader[i]!));
  const summa = (nummer: Iterable<number>) =>
    [...nummer].reduce((hittills, i) => hittills + (version(i).storlek ?? 0), 0);

  // Resultatet av kontrollen. `null` medan den pågår.
  let hinder: api.Hinder[] | null = null;
  let fel = "";
  let kontrollerar = false;
  let andrat = false;

  const yta = ram(plats, "plan", t("Kopiera", "Copy"), tillResultatet(uppdrag.tillbaka));
  const plan = el("div", { className: "plan" });
  const status = el("div", { className: "planstatus" });
  yta.append(plan, status);

  function hoppa(nummer: number[]): void {
    for (const i of nummer) {
      const till = val.get(i);
      if (!till) continue;
      val.delete(i);
      hoppade.set(i, till);
    }
    void kontrollera();
  }

  function hoppaknapp(nummer: number[], vad: string): HTMLElement {
    const element = knapp(t("Hoppa över", "Skip"), () => hoppa(nummer));
    element.ariaLabel = t(`Hoppa över ${vad}`, `Skip ${vad}`);
    return element;
  }

  function ritaDel(till: Till, rubrik: string): HTMLElement[] {
    const nummer = [...val].flatMap(([i, vart]) => (vart === till ? [i] : []));
    if (nummer.length === 0) return [];
    const bytta = (dessa: number[]) => {
      const n = dessa.filter(ersatter).length;
      return n === 0 ? [] : [el("span", { className: "varning" }, t(`${tal(n)} ersätts`, `${tal(n)} replaced`))];
    };
    const filrad = (i: number) => {
      const namn = dela(version(i).sokvag)[1];
      return el(
        "li",
        {},
        el("p", {}, namn, ...(rader[i]!.mapp ? [" ", el("span", { className: "tyst" }, t("tom mapp", "empty folder"))] : [])),
        ...(ersatter(i) ? [el("span", { className: "varning" }, t("Ersätter en fil", "Replaces a file"))] : []),
        hoppaknapp([i], namn),
      );
    };
    const mapprad = ([mapp, dessa]: [string, number[]]) => {
      const nyckel = `${till} ${mapp}`;
      const element = utfallbar(
        [
          el("b", {}, mapptext(mapp)),
          el("span", { className: "tyst" }, antal(dessa)),
          ...bytta(dessa),
          hoppaknapp(dessa, mapptext(mapp)),
        ],
        oppna.has(nyckel),
        () => radvis(dessa, filrad),
        "mapp",
      );
      element.addEventListener("toggle", () => {
        if (element.open) oppna.add(nyckel);
        else oppna.delete(nyckel);
      });
      return el("li", {}, element);
    };
    return [
      el(
        "section",
        { className: `del ${sidklass(till)}` },
        el("h3", {}, rubrik),
        el("p", {}, `${antal(nummer)}, ${storlek(summa(nummer))} `, ...bytta(nummer)),
        ...radvis(gruppera(nummer, (i) => version(i).sokvag), mapprad),
      ),
    ];
  }

  function ritaPlan(): void {
    const topp = yta.scrollTop;
    plan.replaceChildren(
      el("h2", {}, t("Det här ska kopieras", "This will be copied")),
      el(
        "dl",
        {},
        el("dt", { className: "kalla" }, sidnamn("kallan")),
        el("dd", {}, mappar.a.sokvag),
        el("dt", { className: "mal" }, sidnamn("malet")),
        el("dd", {}, mappar.b.sokvag),
      ),
      ...ritaDel("malet", t("Från Källa till Mål", "From Source to Target")),
      ...ritaDel("kallan", t("Från Mål till Källa", "From Target to Source")),
      ...(hoppade.size > 0
        ? [
            el(
              "p",
              { className: "hoppade" },
              t(
                `${antal(hoppade.keys())} hoppas över den här gången. Markeringarna i resultatet finns kvar.`,
                `${antal(hoppade.keys())} skipped this time. The markings in the result remain.`,
              ),
              knapp(t("Ta med dem igen", "Include them again"), () => {
                for (const [i, till] of hoppade) val.set(i, till);
                hoppade.clear();
                void kontrollera();
              }),
            ),
          ]
        : []),
    );
    yta.scrollTop = topp;
  }

  function besked(): HTMLElement[] {
    if (val.size === 0) return [el("p", {}, t("Alla filer hoppas över. Inget kopieras.", "All files are skipped. Nothing will be copied."))];
    if (fel) return [el("p", { className: "fel", role: "alert" }, fel)];
    if (hinder === null) {
      return [
        el("progress", {}),
        el("p", { role: "status" }, t("Kontrollerar filerna och provkör. Inget kopieras.", "Checking the files and doing a trial run. Nothing is copied.")),
      ];
    }
    if (hinder.length === 0) {
      return [
        el(
          "p",
          { className: "ok" },
          t(
            "Filerna är oförändrade sedan jämförelsen och får plats. Provkörningen stämmer. Inget är kopierat än.",
            "The files are unchanged since the comparison and will fit. The trial run matches. Nothing has been copied yet.",
          ),
        ),
        ...([...val.keys()].some(ersatter)
          ? [
              el(
                "p",
                {},
                t(
                  "Filer som ersätts flyttas till papperskorgen på samma disk, och kan återställas därifrån.",
                  "Replaced files are moved to the recycle bin on the same drive, and can be restored from there.",
                ),
              ),
            ]
          : []),
      ];
    }
    const stoppade = new Set(hinder.map((h) => h.sokvag));
    const nummer = [...val.keys()].filter((i) => stoppade.has(version(i).sokvag));
    return [
      el(
        "section",
        { className: "del misslyckade", role: "alert" },
        el("h3", {}, t("Det går inte att kopiera. Inget är kopierat.", "Copying is not possible. Nothing has been copied.")),
        ...radvis(hinder, (h) => el("li", {}, h.sokvag === null ? tt(h.orsak) : `${h.sokvag}: ${tt(h.orsak)}`)),
        el("p", {}, t("Jämför igen, eller hoppa över filerna som inte går att kopiera.", "Compare again, or skip the files that cannot be copied.")),
        el(
          "div",
          { className: "knappar" },
          ...(nummer.length > 0
            ? [knapp(t(`Hoppa över ${antal(nummer)}`, `Skip ${antal(nummer)}`), () => hoppa(nummer))]
            : []),
          knapp(t("Jämför igen", "Compare again"), uppdrag.jamforIgen),
        ),
      ),
    ];
  }

  function ritaStatus(): void {
    const text = antal(val.keys());
    const kopieraknapp = knapp(t(`Kopiera ${text}`, `Copy ${text}`), () => void kopiera(), "viktig");
    kopieraknapp.disabled = val.size === 0 || hinder === null || hinder.length > 0;
    status.replaceChildren(
      ...besked(),
      el("div", { className: "knappar" }, knapp(t("Avbryt allt", "Cancel everything"), uppdrag.tillbaka), kopieraknapp),
    );
  }

  /** Bara det som senast blev kontrollerat går att kopiera. */
  let kontrollerat: [rad: number, till: Till][] = [];
  async function kontrollera(): Promise<void> {
    hinder = null;
    fel = "";
    ritaPlan();
    ritaStatus();
    andrat = true;
    if (kontrollerar) return;
    kontrollerar = true;
    let svar: api.Hinder[] | null = null;
    while (andrat) {
      andrat = false;
      fel = "";
      svar = null;
      kontrollerat = [...val];
      if (kontrollerat.length === 0) continue;
      try {
        svar = await api.forberedKopiering(uppdrag.par, kontrollerat.map(([rad, till]) => ({ rad, till })));
      } catch (orsak) {
        fel = feltext(orsak);
      }
    }
    kontrollerar = false;
    hinder = svar;
    ritaStatus();
  }

  async function kopiera(): Promise<void> {
    const lista = kontrollerat;
    const tillPlanen = () => {
      plats.dataset["steg"] = "plan";
      plats.replaceChildren(
        el("header", {}, tillResultatet(uppdrag.tillbaka), el("h1", {}, t("Kopiera", "Copy"))),
        yta,
      );
      ritaStatus();
    };
    try {
      const svar = await kor(
        plats,
        lista.map(([i, till]) => ({
          sokvag: version(i).sokvag,
          storlek: version(i).storlek ?? 0,
          till,
          ersatter: ersatter(i),
          mapp: rader[i]!.mapp,
        })),
      );
      if ("klar" in svar.svar) {
        uppdrag.klar(svar.svar.klar, lista.map(([i]) => i));
        visaSlutet(plats, svar, svar.svar.klar, {
          tillbaka: () => tillResultatet(uppdrag.tillbaka),
          knappar: () => [
            knapp(t("Jämför igen", "Compare again"), uppdrag.jamforIgen),
            knapp(t("Klar", "Done"), uppdrag.tillbaka, "viktig"),
          ],
          andrat: uppdrag.andrat,
        });
      } else {
        hinder = svar.svar.stoppad;
        tillPlanen();
      }
    } catch (orsak) {
      hinder = null;
      fel = feltext(orsak);
      tillPlanen();
    }
  }

  void kontrollera();
}
