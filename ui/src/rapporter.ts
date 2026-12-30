// Sidorna med rapporter: en enda, en för en hel körning, och listan över alla.
// Härifrån går det att ångra kopior och lägga tillbaka filer ur papperskorgen.

import { filer, innehall, ram, utfor } from "./andring.js";
import * as api from "./api.js";
import type { Kopieringsrapport } from "./api.js";
import { el, fraga, knapp } from "./dom.js";
import {
  iKorgen,
  klockslag,
  lyckades,
  rapportfiler,
  ritaRapport,
  slagnamn,
  type Handtag,
  type Rapportfil,
} from "./kopieringsrapport.js";
import { ritaKorning } from "./korningsrapport.js";
import { feltext, t } from "./sprak.js";
import { visaVersioner } from "./versioner.js";

/** Får veta när något i en rapport har ändrats, så att resultatet stämmer. */
export interface Andrat {
  /** `kopiering` är rapporten som ångrades, med det som nu är ångrat i den. */
  angrat(angring: Kopieringsrapport, kopiering: Kopieringsrapport): void;
  aterstallt(rapport: Kopieringsrapport): void;
}

export interface Besked {
  text: string;
  fel: boolean;
}

/** Knapparna för filerna i en rapport. `igen` visar rapporten på nytt. */
function handtag(plats: HTMLElement, andrat: Andrat, igen: (besked?: Besked) => void): Handtag {
  const tillbaka = () => knapp(t("Till rapporten", "Back to the report"), () => igen(), "bakat");
  const fel = (text: string) => igen({ text, fel: true });

  /** Visar hur det gick: kort om allt gick bra, annars med en egen rapport. */
  function klart(svar: Kopieringsrapport, text: string): void {
    if (svar.lage === "klar" && svar.filer.every(lyckades)) igen({ text, fel: false });
    else visaRapport(plats, svar, tillbaka(), [], andrat);
  }

  async function angra(valda: Rapportfil[]): Promise<void> {
    const ersatta = valda.filter((fil) => fil.ersatter).length;
    const vad = innehall(valda);
    const ja = await fraga(
      t(
        `Ångra kopieringen av ${vad}?\nKopiorna flyttas till papperskorgen${ersatta > 0 ? `, och ${filer(ersatta)} som ersattes läggs tillbaka` : ""}. Först läses original och kopia, så att den sista kopian aldrig flyttas.`,
        `Undo the copying of ${vad}?\nThe copies are moved to the recycle bin${ersatta > 0 ? `, and ${filer(ersatta)} that were replaced are put back` : ""}. The original and the copy are read first, so that the last copy is never moved.`,
      ),
      t("Ångra kopieringen", "Undo the copying"),
      t("Låt vara", "Leave as is"),
    );
    if (!ja) return;
    // En körning som har varit pausad har flera rapporter.
    const tider = new Set(valda.map((fil) => fil.rapport.tid));
    let sist: Kopieringsrapport | null = null;
    for (const tid of tider) {
      const dessa = valda.filter((fil) => fil.rapport.tid === tid);
      const svar = await utfor(plats, t("Ångrar kopieringen", "Undoing the copying"), dessa, () =>
        api.angraKopiering(tid, dessa.map(({ nr }) => nr)),
      );
      if (typeof svar === "string") return fel(svar);
      try {
        andrat.angrat(svar, await api.lasRapport(tid));
      } catch (orsak) {
        return fel(feltext(orsak));
      }
      sist = svar;
      if (svar.lage !== "klar" || !svar.filer.every(lyckades)) break;
    }
    if (sist) klart(sist, t(`✓ Kopieringen av ${vad} är ångrad.`, `✓ The copying of ${vad} is undone.`));
  }

  /** Gör något med filerna i papperskorgen, som läses igen först. */
  async function iPapperskorgen(
    valda: Rapportfil[],
    rubrik: string,
    gor: typeof api.aterstall,
    text: (n: number) => string,
  ): Promise<void> {
    let korg: api.Papperskorg | null;
    try {
      korg = await api.rapportkorg(valda[0]!.rapport.tid);
    } catch (orsak) {
      return fel(feltext(orsak));
    }
    if (!korg) {
      return fel(t("Papperskorgen är inte längre tillåten för mapparna.", "The recycle bin is no longer allowed for the folders."));
    }
    const { version, poster } = korg;
    const nummer = iKorgen(korg, valda);
    if (nummer.length === 0) return fel(t("Filerna ligger inte längre i papperskorgen.", "The files are no longer in the recycle bin."));
    const svar = await utfor(plats, rubrik, nummer.map((nr) => poster[nr]!), () => gor(version, nummer));
    if (typeof svar === "string") return fel(svar);
    andrat.aterstallt(svar);
    klart(svar, text(nummer.length));
  }

  async function bytTillbaka(fil: Rapportfil): Promise<void> {
    const ja = await fraga(
      t(
        "Byta tillbaka till den gamla versionen?\nDen nya versionen flyttas till papperskorgen, och den gamla läggs tillbaka på sin plats.",
        "Swap back to the old version?\nThe new version is moved to the recycle bin, and the old one is put back in its place.",
      ),
      t("Byt tillbaka", "Swap back"),
      t("Låt vara", "Leave as is"),
    );
    if (!ja) return;
    await iPapperskorgen([fil], t("Byter tillbaka filen", "Swapping back the file"), api.bytTillbaka, () =>
      t("✓ Den gamla versionen är tillbaka. Den nya ligger i papperskorgen.", "✓ The old version is back. The new one is in the recycle bin."),
    );
  }

  return {
    angra: (valda) => void angra(valda),
    aterstall: (valda) =>
      void iPapperskorgen(valda, t("Återställer filer", "Restoring files"), api.aterstall, (n) =>
        t(`✓ ${filer(n)} tillbaka på ${n === 1 ? "sin plats" : "sina platser"}.`, `✓ ${filer(n)} put back in place.`),
      ),
    jamfor: (fil) => void visaVersioner(plats, fil, tillbaka(), () => void bytTillbaka(fil)),
  };
}

const beskedrad = (besked?: Besked) =>
  besked ? [el("p", { className: besked.fel ? "fel" : "ok", role: "status" }, besked.text)] : [];

/** Knappen som ångrar allt som går att ångra, och `knappar`. */
function sist(alla: Rapportfil[], hand: Handtag, knappar: HTMLElement[]): HTMLElement[] {
  const gar = alla.filter((fil) => fil.gar);
  const allt = innehall(gar);
  const rad = [
    ...(gar.length > 0
      ? [knapp(t(`Ångra kopieringen av ${allt}`, `Undo the copying of ${allt}`), () => hand.angra(gar))]
      : []),
    ...knappar,
  ];
  return rad.length > 0 ? [el("div", { className: "knappar" }, ...rad)] : [];
}

const INGET: Andrat = { angrat: () => {}, aterstallt: () => {} };

export function visaRapport(
  plats: HTMLElement,
  rapport: Kopieringsrapport,
  tillbaka: HTMLElement,
  knappar: HTMLElement[] = [],
  andrat: Andrat = INGET,
  besked?: Besked,
): void {
  const yta = ram(plats, "rapport", slagnamn(rapport.slag), tillbaka);
  const visa = (visad: Kopieringsrapport, nytt?: Besked) => visaRapport(plats, visad, tillbaka, knappar, andrat, nytt);
  const hand = handtag(plats, andrat, (nytt) => {
    // Det som är ångrat står i den sparade rapporten.
    api.lasRapport(rapport.tid).then(
      (ny) => visa(ny, nytt),
      (orsak: unknown) => visa(rapport, { text: feltext(orsak), fel: true }),
    );
  });
  yta.append(...beskedrad(besked), ...ritaRapport(rapport, hand), ...sist(rapportfiler(rapport), hand, knappar));
}

/** En rapport för hela körningen: ett schema, eller en kopiering som har pausats. */
export async function visaKorning(
  plats: HTMLElement,
  id: string,
  tillbaka: HTMLElement,
  andrat: Andrat = INGET,
  knappar: HTMLElement[] = [],
  besked?: Besked,
): Promise<void> {
  const igen = (nytt?: Besked) => void visaKorning(plats, id, tillbaka, andrat, knappar, nytt);
  const yta = ram(plats, "laser", t("Rapport", "Report"), tillbaka);
  try {
    const korning = await api.lasKorning(id);
    // Något annat kan ha öppnats under tiden.
    if (!yta.isConnected) return;
    const hand = handtag(plats, andrat, igen);
    const fortsatt = knappar.some((k) => k.textContent === t("Fortsätt", "Continue"));
    const [delar, alla] = ritaKorning(korning, hand, fortsatt);
    plats.querySelector("h1")!.textContent = korning.schema ?? t("Kopiering", "Copying");
    yta.append(...beskedrad(besked), ...delar, ...sist(alla, hand, knappar));
    plats.dataset["steg"] = "rapport";
  } catch (orsak) {
    yta.append(el("p", { className: "fel", role: "alert" }, feltext(orsak)));
  }
}

/** De tidigare rapporterna, den nyaste först. */
export async function visaRapporter(plats: HTMLElement, tillbaka: () => void, andrat: Andrat, fel = ""): Promise<void> {
  const yta = ram(
    plats,
    "rapporter",
    t("Tidigare rapporter", "Earlier reports"),
    knapp(t("Till mapparna", "Back to folders"), tillbaka, "bakat"),
  );
  let sparade: api.Rapportrad[] = [];
  try {
    sparade = await api.rapporter();
  } catch (orsak) {
    fel ||= feltext(orsak);
  }
  const igen = (orsak = "") => void visaRapporter(plats, tillbaka, andrat, orsak);
  const bakat = () => knapp(t("Tidigare rapporter", "Earlier reports"), () => igen(), "bakat");
  function oppna(tid: string): void {
    api.lasRapport(tid).then(
      (rapport) => visaRapport(plats, rapport, bakat(), [], andrat),
      (orsak: unknown) => igen(feltext(orsak)),
    );
  }
  yta.append(
    ...(fel ? [el("p", { className: "fel", role: "alert" }, fel)] : []),
    sparade.length === 0
      ? el("p", { className: "tyst" }, t("Det finns inga rapporter än.", "There are no reports yet."))
      : el(
          "ul",
          { className: "rapporter" },
          ...sparade.map((rad) => {
            const [tid, vad, visa] =
              "rapport" in rad
                ? [rad.rapport[0], slagnamn(rad.rapport[1]), () => oppna(rad.rapport[0])]
                : [
                    rad.korning.korning.borjade,
                    (rad.korning.schema === null ? t("Kopiering", "Copying") : t(`Schemat ${rad.korning.schema}`, `The schedule ${rad.korning.schema}`)) +
                      (rad.korning.korning.pausad ? t(", pausad", ", paused") : ""),
                    () => void visaKorning(plats, rad.korning.id, bakat(), andrat),
                  ];
            const element = knapp(klockslag(tid), visa);
            element.append(el("span", { className: "tyst" }, ` ${vad}`));
            return el("li", {}, element);
          }),
        ),
  );
}
