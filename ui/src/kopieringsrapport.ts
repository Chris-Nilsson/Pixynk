// Rapporten över en kopiering, eller något som gjordes med papperskorgen: hur
// det gick, och vad som hände på varje sida.

import { rapportkorg, visaFil, type Kopieradfil, type Kopieringsrapport, type Papperskorg, type Slag, type Till } from "./api.js";
import { el, knapp } from "./dom.js";
import { dela, gruppera, mapptext, radvis, utfallbar } from "./grupper.js";
import { filer as antalFiler, innehall as antalPoster } from "./andring.js";
import { antal, feltext, t, tal, tt } from "./sprak.js";

/** Så många filer visas utan att mapparna behöver fällas ut. */
const FA = 10;

/** En fil i en rapport, som också vet vilken rapport det är. */
export interface Rapportfil extends Kopieradfil {
  nr: number;
  rapport: Kopieringsrapport;
  angrad: boolean;
  /** Om kopieringen av filen går att ångra. */
  gar: boolean;
}

/** Det som går att göra med filerna i en rapport. */
export interface Handtag {
  angra(filer: Rapportfil[]): void;
  /** Lägger tillbaka filer ur papperskorgen. Alla ska ha samma mappar. */
  aterstall(filer: Rapportfil[]): void;
  /** Visar den gamla och den nya versionen av en ersatt fil. */
  jamfor(fil: Rapportfil): void;
}

const korgnyckel = (till: Till, tid: string | null, sokvag: string) => `${till}|${tid}|${sokvag}`;
const filnyckel = (fil: Rapportfil) => korgnyckel(fil.till, fil.rapport.tid, fil.sokvag);
/** Numren i papperskorgen. */
const korgnummer = (korg: Papperskorg) =>
  new Map(korg.poster.map(({ till, sokvag, flyttad }, nr) => [korgnyckel(till, flyttad, sokvag), nr]));

/** Vad som finns kvar i papperskorgen av filerna i rapporterna för två mappar. */
class Korgkoll {
  private svar: Promise<Map<string, number> | null> | null = null;

  /** `null` om det inte går att veta. */
  async finns(fil: Rapportfil): Promise<boolean | null> {
    this.svar ??= rapportkorg(fil.rapport.tid).then(
      (korg) => korg && korgnummer(korg),
      () => null,
    );
    const poster = await this.svar;
    return poster && poster.has(filnyckel(fil));
  }
}

/** Numret i papperskorgen för varje fil som ligger kvar där. */
export function iKorgen(korg: Papperskorg, filer: Rapportfil[]): number[] {
  const nummer = korgnummer(korg);
  return filer.flatMap((fil) => nummer.get(filnyckel(fil)) ?? []).sort((a, b) => a - b);
}

export const sidnamn = (till: Till) =>
  till === "malet" ? t("Mål", "Target") : t("Källa", "Source");
export const sidklass = (till: Till) => (till === "malet" ? "mal" : "kalla");

/** `2026-12-27 14.30.05` med vanligt klockslag. */
export const klockslag = (tid: string) =>
  tid.replace(/ (\d\d)\.(\d\d)\.(\d\d)$/, " $1:$2:$3");

export const lyckades = (fil: Kopieradfil) => fil.utfall?.fel === null;
/** Kopian finns, men användaren stoppade innan den var kontrollerad. */
export const overifierad = (fil: Kopieradfil) => fil.utfall?.overifierad === true;

/** Det blev aldrig filens tur innan användaren avbröt. Det är inget fel. */
export const hannInte = (rapport: Kopieringsrapport, fil: Kopieradfil) =>
  rapport.lage === "avbruten" && fil.utfall === null;

export const verifieradBetyder = () =>
  t(
    "Verifierad betyder att hela kopian är läst och har samma innehåll som originalet.",
    "Verified means that the whole copy has been read and has the same content as the original.",
  );

/** Vad som har hänt med det som låg på platserna förut. */
export function omPapperskorgen(filer: Kopieradfil[]): string {
  const n = filer.filter((fil) => fil.utfall?.undanlagd).length;
  return n > 0
    ? t(
        `${antalFiler(n)} lades i papperskorgen och kan läggas tillbaka. Inget är raderat för gott.`,
        `${antalFiler(n)} went to the recycle bin and can be put back. Nothing is permanently deleted.`,
      )
    : t("Inga filer har ersatts eller tagits bort.", "No files have been replaced or removed.");
}

/** Orden för det som rapporten handlar om. */
function ord({ slag, filer }: Kopieringsrapport) {
  switch (slag) {
    case "kopiering":
      return {
        namn: t("Kopieringen", "The copying"),
        gjort: t("kopierat och verifierat", "copied and verified"),
        gjorda: t("kopierade och verifierade", "copied and verified"),
        gjord: t("kopierad och verifierad", "copied and verified"),
        inte: [t("fil är inte kopierad", "file was not copied"), t("filer är inte kopierade", "files were not copied")],
        hann: t("hann inte kopieras", "not copied in time"),
        inga: t("Inga filer har kopierats hit.", "No files have been copied here."),
        forklaring: `${verifieradBetyder()} ${omPapperskorgen(filer)}`,
      } as const;
    case "omflytt":
      return {
        namn: t("Flytten", "The move"),
        gjort: t("flyttat", "moved"),
        gjorda: t("flyttade", "moved"),
        gjord: t("flyttad", "moved"),
        inte: [t("fil är inte flyttad", "file was not moved"), t("filer är inte flyttade", "files were not moved")],
        hann: t("hann inte flyttas", "not moved in time"),
        inga: t("Inga filer har flyttats här.", "No files have been moved here."),
        forklaring: t(
          "Båda filerna är lästa och hade samma innehåll. Gamla mappar är kvar, även om de blev tomma. Inget är raderat för gott.",
          "Both files were read and had the same content. Old folders remain, even if they became empty. Nothing is permanently deleted.",
        ),
      } as const;
    case "papperskorg":
      return {
        namn: t("Flytten till papperskorgen", "The move to the recycle bin"),
        gjort: t("flyttat till papperskorgen", "moved to the recycle bin"),
        gjorda: t("flyttade till papperskorgen", "moved to the recycle bin"),
        inte: [t("fil är inte flyttad", "file was not moved"), t("filer är inte flyttade", "files were not moved")],
        hann: t("hann inte flyttas", "not moved in time"),
        inga: t("Inga filer har flyttats härifrån.", "No files have been moved from here."),
        forklaring: t("Filerna kan återställas ur papperskorgen. Inget är raderat för gott.", "The files can be restored from the recycle bin. Nothing is permanently deleted."),
      } as const;
    case "angring":
      return {
        namn: t("Ångrandet", "The undoing"),
        gjort: t("ångrat", "undone"),
        gjorda: t("ångrade", "undone"),
        inte: [t("fil är inte ångrad", "file was not undone"), t("filer är inte ångrade", "files were not undone")],
        hann: t("hann inte ångras", "not undone in time"),
        inga: t("Inget har ångrats här.", "Nothing has been undone here."),
        forklaring: filer.some((fil) => fil.fran !== null)
          ? t("Filerna ligger på sina gamla platser igen. Inget är raderat för gott.", "The files are in their old places again. Nothing is permanently deleted.")
          : t(
          "Kopiorna ligger i papperskorgen, och filer som hade ersatts är tillbaka. Inget är raderat för gott.",
          "The copies are in the recycle bin, and files that had been replaced are back. Nothing is permanently deleted.",
        ),
      } as const;
    case "aterstallning":
      return {
        namn: t("Återställningen", "The restoring"),
        gjort: t("återställt", "restored"),
        gjorda: t("återställda", "restored"),
        inte: [t("fil är inte återställd", "file was not restored"), t("filer är inte återställda", "files were not restored")],
        hann: t("hann inte återställas", "not restored in time"),
        inga: t("Inga filer har återställts hit.", "No files have been restored here."),
        forklaring: t("Filerna som inte gick att återställa ligger kvar i papperskorgen.", "Files that could not be restored are still in the recycle bin."),
      } as const;
    case "radering":
      return {
        namn: t("Raderingen", "The deletion"),
        gjort: t("raderat för gott", "permanently deleted"),
        gjorda: t("raderade för gott", "permanently deleted"),
        inte: [t("fil är inte raderad", "file was not deleted"), t("filer är inte raderade", "files were not deleted")],
        hann: t("hann inte raderas", "not deleted in time"),
        inga: t("Inga filer härifrån har raderats.", "No files from here have been deleted."),
        forklaring: t("Bara filer i papperskorgen har raderats.", "Only files in the recycle bin have been deleted."),
      } as const;
  }
}

/** Vad rapporten handlar om, i listan över rapporter. */
export function slagnamn(slag: Slag): string {
  return {
    kopiering: t("Kopiering", "Copying"),
    papperskorg: t("Flytt till papperskorgen", "Move to the recycle bin"),
    angring: t("Ångrat", "Undone"),
    aterstallning: t("Återställning", "Restoring"),
    omflytt: t("Flyttade och omdöpta filer", "Moved and renamed files"),
    radering: t("Radering ur papperskorgen", "Deletion from the recycle bin"),
  }[slag];
}

export function rapportrubrik(rapport: Kopieringsrapport): [text: string, allt: boolean] {
  const texter = ord(rapport);
  const { namn, gjort } = texter;
  if (rapport.lage === "avbruten") {
    const n = rapport.angrade.length;
    const angrat = n > 0 ? t(`, ${tal(n)} ${n === 1 ? "är ångrad" : "är ångrade"}`, `, ${tal(n)} undone`) : "";
    return [t(`${namn} stoppades`, `${namn} was stopped`) + angrat, false];
  }
  if (rapport.lage === "ofullstandig") {
    return [t(`${namn} stoppades innan rapporten blev klar`, `${namn} stopped before the report was finished`), false];
  }
  const angrade = rapport.angrade.length;
  if (angrade > 0) {
    const klara = rapport.filer.filter(lyckades).length;
    const [kvar, fel] = [klara - angrade, rapport.filer.length - klara];
    if (kvar === 0 && fel === 0) return [t(`${namn} är ångrad`, `${namn} is undone`), true];
    const delar = [
      t(
        `${tal(kvar)} ${kvar === 1 ? `fil är ${"gjord" in texter ? texter.gjord : ""}` : `filer är ${texter.gjorda}`}`,
        `${tal(kvar)} ${kvar === 1 ? "file is" : "files are"} ${texter.gjorda}`,
      ),
      t(`${tal(angrade)} är ${angrade === 1 ? "ångrad" : "ångrade"}`, `${tal(angrade)} undone`),
      ...(fel > 0 ? [t(`${tal(fel)} gick inte`, `${tal(fel)} failed`)] : []),
    ];
    return [delar.join(", "), fel === 0];
  }
  return rapport.filer.every(lyckades)
    ? [t(`Allt är ${gjort}`, `Everything is ${gjort}`), true]
    : [t(`Allt blev inte ${gjort}`, `Not everything was ${gjort}`), false];
}

/** Filerna som finns kvar och går att ångra. */
export const kanAngras = (rapport: Kopieringsrapport): number[] =>
  rapport.slag === "kopiering"
    ? rapport.filer.flatMap((fil, nr) =>
        // En kopia som inte hann verifieras jämförs med originalet när den ångras.
        (overifierad(fil) || (lyckades(fil) && (fil.mapp || fil.utfall!.summa !== null))) && !rapport.angrade.includes(nr) ? [nr] : [],
      )
    : [];

export function rapportfiler(rapport: Kopieringsrapport): Rapportfil[] {
  const [angrade, gar] = [new Set(rapport.angrade), new Set(kanAngras(rapport))];
  return rapport.filer.map((fil, nr) => ({ ...fil, nr, rapport, angrad: angrade.has(nr), gar: gar.has(nr) }));
}

export const siffra = (n: number, text: string, klass = "") =>
  el("div", { className: `siffra ${klass}` }, el("b", {}, tal(n)), el("span", {}, text));

const arKopiering = (fil: Rapportfil) => fil.rapport.slag === "kopiering";
/** Filen lades i papperskorgen, och inget annat kom i stället. */
const slangd = (fil: Rapportfil) => fil.rapport.slag === "papperskorg";

/** Om det ligger en fil på platsen, så långt som rapporten vet. */
function finnsKvar(fil: Rapportfil): boolean {
  const { slag } = fil.rapport;
  if (overifierad(fil)) return true;
  if (!lyckades(fil)) return false;
  if (slag === "kopiering") return !fil.angrad || fil.ersatter;
  if (slag === "omflytt") return !fil.angrad;
  return slag === "aterstallning" || (slag === "angring" && (fil.ersatter || fil.fran !== null));
}

const medSida = (fil: Rapportfil) =>
  el(
    "p",
    {},
    el("span", { className: `sidmarke ${sidklass(fil.till)}` }, (arKopiering(fil) ? t("Till ", "To ") : "") + sidnamn(fil.till)),
    ` ${fil.sokvag}`,
  );

/** Hur många nya, ersatta och ångrade filer, med ord. */
export function innehall(filer: Rapportfil[]): string {
  if (!filer.every(arKopiering)) return antalPoster(filer);
  const borta = filer.filter((fil) => fil.angrad).length;
  const bytta = filer.filter((fil) => fil.ersatter && !fil.angrad).length;
  const mappar = filer.filter((fil) => fil.mapp && !fil.angrad).length;
  const nya = filer.length - bytta - borta - mappar;
  return [
    ...(nya > 0 ? [antal(nya, t("ny fil", "new file"), t("nya filer", "new files"))] : []),
    ...(mappar > 0 ? [antal(mappar, t("ny tom mapp", "new empty folder"), t("nya tomma mappar", "new empty folders"))] : []),
    ...(bytta > 0 ? [antal(bytta, t("ersatt fil", "replaced file"), t("ersatta filer", "replaced files"))] : []),
    ...(borta > 0 ? [antal(borta, t("ångrad", "undone"), t("ångrade", "undone"))] : []),
  ].join(", ");
}

/** Ritar filerna som hör till två mappar, med knappar som gör något med dem. */
export class Rapportritare {
  /** Säger varför en fil inte gick att visa. */
  readonly fel = el("p", { className: "fel", role: "alert" });
  private readonly korg = new Korgkoll();

  constructor(private readonly handtag: Handtag) {}

  private visa(text: string, fil: Rapportfil, undanlagd = false): HTMLElement {
    return knapp(
      text,
      () => {
        this.fel.textContent = "";
        visaFil(fil.rapport.tid, fil.nr, undanlagd).catch((orsak: unknown) => {
          this.fel.textContent = feltext(orsak);
          this.fel.scrollIntoView({ block: "center" });
        });
      },
      "lank",
    );
  }

  /** Det som rör filen i papperskorgen. Fylls i när papperskorgen är läst. */
  private narKorgen(filer: Rapportfil[], bygg: (kvar: Rapportfil[], okant: boolean) => HTMLElement[]): HTMLElement {
    const plats = el("span", { className: "lankar" });
    void Promise.all(filer.map(async (fil) => [fil, await this.korg.finns(fil)] as const)).then((svar) => {
      plats.append(
        ...bygg(
          svar.flatMap(([fil, finns]) => (finns === false ? [] : [fil])),
          svar.some(([, finns]) => finns === null),
        ),
      );
    });
    return plats;
  }

  private aterstall(filer: Rapportfil[]): HTMLElement {
    return this.narKorgen(filer, (kvar, okant) =>
      kvar.length > 0 && !okant ? [knapp(t("Återställ", "Restore"), () => this.handtag.aterstall(kvar))] : [],
    );
  }

  private ersatt(fil: Rapportfil): HTMLElement {
    return this.narKorgen([fil], (kvar) =>
      kvar.length > 0
        ? [
            knapp(t("Jämför versionerna", "Compare the versions"), () => this.handtag.jamfor(fil)),
            this.visa(t("Visa den ersatta filen", "Show the replaced file"), fil, true),
          ]
        : [el("span", { className: "tyst" }, t("Den gamla versionen ligger inte längre i papperskorgen.", "The old version is no longer in the recycle bin."))],
    );
  }

  private slangd(fil: Rapportfil): HTMLElement {
    return this.narKorgen([fil], (kvar) =>
      kvar.length > 0
        ? [this.visa(t("Visa i papperskorgen", "Show in the recycle bin"), fil, true)]
        : [el("span", { className: "tyst" }, t("Ligger inte längre i papperskorgen.", "No longer in the recycle bin."))],
    );
  }

  private lankar(fil: Rapportfil): HTMLElement[] {
    if (!fil.utfall?.undanlagd || fil.angrad) return [];
    if (arKopiering(fil) && (lyckades(fil) || overifierad(fil))) return [this.ersatt(fil)];
    return [slangd(fil) ? this.slangd(fil) : this.visa(t("Visa i papperskorgen", "Show in the recycle bin"), fil, true)];
  }

  /** Knappen som visar och den som ändrar, i var sin spalt. */
  private spalter(filer: Rapportfil[], visa: string): HTMLElement[] {
    const kvar = filer.find(finnsKvar);
    const kan = filer.filter((fil) => fil.gar);
    const andra = filer.every((fil) => fil.angrad)
      ? [el("span", { className: "sidmarke" }, t("Ångrad", "Undone"))]
      : filer.every(slangd)
        ? [this.aterstall(filer)]
        : kan.length > 0
          ? [knapp(t("Ångra", "Undo"), () => this.handtag.angra(kan))]
          : [];
    return [
      el("span", { className: "visa" }, ...(kvar ? [this.visa(visa, kvar)] : [])),
      ...(filer.every((fil) => arKopiering(fil) || slangd(fil)) ? [el("span", { className: "angra" }, ...andra)] : []),
    ];
  }

  private filrad(fil: Rapportfil): HTMLElement {
    const { slag } = fil.rapport;
    const text = (rad: string) => el("p", { className: "tyst" }, rad);
    return el(
      "li",
      {},
      el("p", {}, dela(fil.sokvag)[1], ...(fil.mapp ? [" ", el("span", { className: "tyst" }, t("tom mapp", "empty folder"))] : [])),
      ...this.spalter([fil], fil.mapp ? t("Visa mappen", "Show the folder") : t("Visa filen", "Show the file")),
      ...(slag === "omflytt" && fil.fran !== null
        ? [text(fil.angrad ? t(`Ligger igen i ${fil.fran}`, `Back in ${fil.fran}`) : t(`Låg förut i ${fil.fran}`, `Was in ${fil.fran}`))]
        : []),
      ...(slag === "angring" && fil.ersatter ? [text(t("Filen som ersattes är tillbaka.", "The file that was replaced is back."))] : []),
      ...(arKopiering(fil) && fil.ersatter && fil.utfall?.undanlagd && !fil.angrad
        ? [text(t(`Ersatte en fil. Den gamla lades i ${fil.utfall.undanlagd}`, `Replaced a file. The old one was put in ${fil.utfall.undanlagd}`))]
        : []),
      el("div", {}, ...this.lankar(fil)),
    );
  }

  /** Filerna mapp för mapp. */
  mappar(filer: Rapportfil[]): HTMLElement[] {
    return radvis(gruppera(filer, (fil) => fil.sokvag), ([namn, har]) =>
      el(
        "li",
        {},
        utfallbar(
          [
            el("b", {}, mapptext(namn)),
            el("span", { className: "tyst" }, innehall(har)),
            ...this.spalter(har, t("Visa mappen", "Show the folder")),
          ],
          filer.length <= FA,
          () => radvis(har, (fil) => this.filrad(fil)),
          "mapp",
        ),
      ),
    );
  }

  /** Ersatta filer med hela sökvägen och åt vilket håll de kopierades. */
  ersatta(filer: Rapportfil[]): HTMLElement[] {
    return radvis(filer, (fil) => {
      const rad = this.filrad(fil);
      const fran: Till = fil.till === "malet" ? "kallan" : "malet";
      rad.querySelector("p")?.replaceWith(
        el(
          "p",
          {},
          el("span", { className: `sidmarke ${sidklass(fil.till)}` }, `${sidnamn(fran)} → ${sidnamn(fil.till)}`),
          ` ${fil.sokvag}`,
        ),
      );
      return rad;
    });
  }

  /** Filer som inte blev klara, var och en med sin sida och varför. */
  lista(filer: Rapportfil[], klass: string): HTMLElement[] {
    return radvis(filer, (fil) =>
      el(
        "li",
        {},
        medSida(fil),
        el(
          "p",
          { className: klass },
          fil.utfall?.fel ? tt(fil.utfall.fel) : t("Filen hann inte kontrolleras", "The file was not checked in time"),
        ),
        el("div", {}, ...this.lankar(fil)),
      ),
    );
  }
}

/** Filerna som är kopierade men inte kontrollerade. */
/** `pausad` är sant om kopieringen är pausad och kan fortsätta. */
export function overifieradeDel(filer: Rapportfil[], pausad = false): HTMLElement[] {
  if (filer.length === 0) return [];
  return [
    el(
      "section",
      { className: "del vantande" },
      el(
        "h3",
        {},
        antal(filer.length, t("fil är kopierad men inte verifierad", "file is copied but not verified"), t("filer är kopierade men inte verifierade", "files are copied but not verified")),
      ),
      el(
        "p",
        { className: "tyst" },
        pausad
          ? t(
              "De verifieras när du väljer Fortsätt: hela innehållet läses, på båda sidor. De går också att ångra.",
              "They are verified when you choose Continue: their whole content is read on both sides. They can also be undone.",
            )
          : t(
              "Nästa gång mapparna jämförs läses hela innehållet i dem, på båda sidor. De går också att ångra.",
              "The next time the folders are compared, their whole content is read on both sides. They can also be undone.",
            ),
      ),
      ...radvis(filer, (fil) => el("li", {}, medSida(fil))),
    ),
  ];
}

/** Filerna som aldrig blev av, hopfällda. */
export const utelamnade = (filer: Rapportfil[], text: string): HTMLElement[] =>
  filer.length === 0
    ? []
    : [
        utfallbar([`${antalFiler(filer.length)} ${text}`], false, () =>
          radvis(filer, (fil) => el("li", {}, medSida(fil))),
        ),
      ];

export const meddelanden = (rapporter: Kopieringsrapport[]): HTMLElement[] => {
  const alla = rapporter.flatMap((rapport) => rapport.meddelanden);
  return alla.length === 0
    ? []
    : [utfallbar([t("Meddelanden", "Messages")], false, () => radvis(alla, (m) => el("li", {}, tt(m))))];
};

export function ritaRapport(rapport: Kopieringsrapport, handtag: Handtag): HTMLElement[] {
  const kopiering = rapport.slag === "kopiering";
  const texter = ord(rapport);
  const ritare = new Rapportritare(handtag);
  const alla = rapportfiler(rapport);
  const klara = alla.filter(lyckades);
  const kvar = klara.filter((fil) => !fil.angrad);
  const kvarvarande = kvar.filter((fil) => !fil.mapp);
  const mappar = kvar.length - kvarvarande.length;
  const ersatta = kvarvarande.filter((fil) => fil.ersatter);
  const vantande = alla.filter((fil) => hannInte(rapport, fil));
  const overifierade = alla.filter(overifierad);
  const misslyckade = alla.filter((fil) => !lyckades(fil) && !hannInte(rapport, fil) && !overifierad(fil));
  const [rubrik, allt] = rapportrubrik(rapport);
  // Ett avbrott som användaren valde är inget fel.
  const lugnt = rapport.lage === "avbruten" && misslyckade.length === 0 && rapport.meddelanden.length === 0;

  function sida(till: Till): HTMLElement {
    const har = klara.filter((fil) => fil.till === till);
    const antalMappar = gruppera(har, (fil) => fil.sokvag).length;
    return el(
      "section",
      { className: `del spalter ${sidklass(till)}` },
      el("h3", {}, sidnamn(till)),
      el("p", { className: "tyst" }, till === "malet" ? rapport.mal : rapport.kalla),
      ...(har.length === 0
        ? [el("p", {}, texter.inga)]
        : [
            el("p", {}, `${innehall(har)} ${t("i", "in")} ${antal(antalMappar, t("mapp", "folder"), t("mappar", "folders"))}`),
            ...ritare.mappar(har),
          ]),
    );
  }

  return [
    el("p", { className: "tyst" }, t(`Rapport ${klockslag(rapport.tid)}`, `Report ${klockslag(rapport.tid)}`)),
    el("h2", { className: allt ? "ok" : lugnt ? "" : "fel" }, rubrik),
    el(
      "div",
      { className: "siffror" },
      siffra(kvarvarande.length, texter.gjorda),
      ...(kopiering ? [siffra(ersatta.length, t("av dem ersatte en fil", "of them replaced a file"))] : []),
      ...(mappar > 0 ? [siffra(mappar, kopiering ? t("tomma mappar skapade", "empty folders created") : t("tomma mappar", "empty folders"))] : []),
      ...(rapport.angrade.length > 0 ? [siffra(rapport.angrade.length, t("ångrade efteråt", "undone afterwards"))] : []),
      ...(overifierade.length > 0 ? [siffra(overifierade.length, t("kopierade men inte verifierade", "copied but not verified"))] : []),
      ...(vantande.length > 0 ? [siffra(vantande.length, texter.hann)] : []),
      siffra(misslyckade.length, t("gick inte", "failed"), misslyckade.length > 0 ? "fel" : ""),
    ),
    el("p", { className: "tyst" }, texter.forklaring),
    ritare.fel,
    ...(misslyckade.length > 0
      ? [
          el(
            "section",
            { className: "del misslyckade" },
            el("h3", {}, antal(misslyckade.length, ...texter.inte)),
            ...ritare.lista(misslyckade, "fel"),
          ),
        ]
      : []),
    ...overifieradeDel(overifierade),
    sida("kallan"),
    sida("malet"),
    ...utelamnade(vantande, texter.hann),
    ...meddelanden([rapport]),
  ];
}
