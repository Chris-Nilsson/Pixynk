// En rapport för en hel körning: allt som hände på varje sida, även filer som
// lades i papperskorgen, tomma mappar och det som väntar.

import type { Kopieringsrapport, Korningsrapport, Parkorning, Schemafiler, Till } from "./api.js";
import { el } from "./dom.js";
import { gruppera, mapptext, radvis, utfallbar } from "./grupper.js";
import { kvarAv, nar, summa } from "./handelser.js";
import {
  hannInte,
  innehall,
  lyckades,
  meddelanden,
  omPapperskorgen,
  overifierad,
  overifieradeDel,
  rapportfiler,
  Rapportritare,
  sidklass,
  sidnamn,
  siffra,
  utelamnade,
  verifieradBetyder,
  type Handtag,
  type Rapportfil,
} from "./kopieringsrapport.js";
import { byggGrupp } from "./schemafiler.js";
import { antal, t, tt } from "./sprak.js";

/** Varje fil en gång, som den blev till slut, även om körningen har pausats. */
function slutliga(rapporter: Kopieringsrapport[], verifierade: Set<string>): Rapportfil[] {
  const alla = new Map<string, Rapportfil>();
  for (const fil of rapporter.flatMap(rapportfiler)) {
    const nyckel = `${fil.till}|${fil.rapport.slag}|${fil.sokvag}`;
    if (fil.utfall || !alla.has(nyckel)) alla.set(nyckel, fil);
  }
  return [...alla.values()].map((fil) =>
    overifierad(fil) && verifierade.has(fil.sokvag)
      ? { ...fil, utfall: { ...fil.utfall!, fel: null, overifierad: undefined } }
      : fil,
  );
}

function rubrik({ schema, korning, stoppad }: Korningsrapport): [text: string, klass: string] {
  const { par } = korning;
  const namn = schema === null ? t("Kopieringen", "The copying") : t("Körningen", "The run");
  if (korning.pausad) return [t(`${namn} är pausad`, `${namn} is paused`), ""];
  if (!korning.klar) return [t(`${namn} blev inte klar`, `${namn} did not finish`), "fel"];
  if (summa(par, "misslyckade") > 0) return [t("Allt gick inte att föra över", "Not everything could be transferred"), "fel"];
  if (stoppad && summa(par, "overifierade") === 0) return [t(`${namn} stoppades`, `${namn} was stopped`), ""];
  if (par.some((p) => p.titta && p.besked)) return [t(`${namn} stoppades`, `${namn} was stopped`), "fel"];
  if (summa(par, "overifierade") > 0) return [t(`${namn} stoppades innan allt var verifierat`, `${namn} was stopped before everything was verified`), ""];
  const vantar = summa(par, "vantar") + summa(par, "raderade") + summa(par, "andrade");
  if (vantar > 0) return [t(`${namn} är klar, men allt är inte lika`, `${namn} is done, but not everything is identical`), ""];
  return [t(`${namn} är klar`, `${namn} is done`), "ok"];
}

function siffror(par: Parkorning[], schema: boolean): HTMLElement {
  const n = (falt: Parameters<typeof summa>[1]) => summa(par, falt);
  const alltid: [number, string, string?, string?][] = [
    [n("kopierade"), t("kopierade och verifierade", "copied and verified")],
    [n("ersatta"), t("av dem ersatte en fil", "of them replaced a file"), "", ".ersatta"],
    ...(schema ? [[n("slangda"), t("lagda i papperskorgen", "moved to the recycle bin"), "", ".slangda"] as [number, string, string, string]] : []),
    ...(schema
      ? [[n("vantar") + n("raderade"), t("väntar på dig", "waiting for you"), n("vantar") + n("raderade") > 0 ? "varning" : "", ".vantar"] as [number, string, string, string]]
      : []),
    [n("misslyckade"), t("gick inte", "failed"), n("misslyckade") > 0 ? "fel" : "", ".misslyckade"],
  ];
  const ibland: [number, string][] = [
    [n("efterat"), t("kopior från förut verifierade", "earlier copies verified")],
    [n("overifierade"), t("kopierade men inte verifierade", "copied but not verified")],
    [n("andrade"), t("ändrade eller borttagna under pausen", "changed or removed during the pause")],
    [n("nya_mappar"), t("tomma mappar skapade", "empty folders created")],
    [n("borttagna_mappar"), t("tomma mappar borttagna", "empty folders removed")],
  ];
  return el(
    "div",
    { className: "siffror" },
    ...[...alltid, ...ibland.filter(([antal]) => antal > 0)].map(([antal, text, klass, mal]) => {
      const ruta = siffra(antal, text, klass);
      if (antal > 0 && mal) {
        // Rutan hoppar till filerna den räknar.
        ruta.classList.add("klickbar");
        ruta.title = t("Visa filerna", "Show the files");
        ruta.addEventListener("click", () => {
          ruta.closest(".kopieringsyta, main, body")?.querySelector(mal)?.scrollIntoView({ behavior: "smooth", block: "start" });
        });
      }
      return ruta;
    }),
  );
}

/** Allt som hände på en sida. */
function sida(till: Till, plats: string, filer: Rapportfil[], borttagna: string[], ritare: Rapportritare): HTMLElement {
  const har = filer.filter((fil) => fil.till === till && lyckades(fil));
  // De ersatta visas överst, under Ändrade filer.
  const hit = har.filter((fil) => fil.rapport.slag === "kopiering" && !(fil.ersatter && !fil.angrad));
  const bort = har.filter((fil) => fil.rapport.slag === "papperskorg");
  const mappar = (dessa: Rapportfil[]) => {
    const n = gruppera(dessa, (fil) => fil.sokvag).length;
    return `${innehall(dessa)} ${t("i", "in")} ${antal(n, t("mapp", "folder"), t("mappar", "folders"))}`;
  };
  return el(
    "section",
    { className: `del spalter ${sidklass(till)}` },
    el("h3", {}, sidnamn(till)),
    el("p", { className: "tyst" }, plats),
    ...(bort.length > 0
      ? [
          el("h4", { className: "slangda" }, t("Lagt i papperskorgen: ", "Moved to the recycle bin: ") + mappar(bort)),
          el("p", { className: "tyst" }, t("De är raderade på andra sidan.", "They are deleted on the other side.")),
          ...ritare.mappar(bort),
        ]
      : []),
    ...(hit.length > 0 ? [el("h4", {}, t("Kopierat hit: ", "Copied here: ") + mappar(hit)), ...ritare.mappar(hit)] : []),
    ...(borttagna.length > 0
      ? [
          utfallbar(
            [antal(borttagna.length, t("tom mapp borttagen", "empty folder removed"), t("tomma mappar borttagna", "empty folders removed"))],
            borttagna.length <= 10,
            () => radvis(borttagna, (mapp) => el("li", {}, el("p", {}, mapptext(mapp)))),
          ),
        ]
      : []),
    ...(har.length + borttagna.length === 0 ? [el("p", {}, t("Inget är ändrat här.", "Nothing has changed here."))] : []),
  );
}

/** Rapporten, och alla filer i den. */
/** `fortsatt` är sant om rapporten har en knapp som fortsätter. */
export function ritaKorning(rapport: Korningsrapport, handtag: Handtag, fortsatt = false): [HTMLElement[], Rapportfil[]] {
  const { korning } = rapport;
  const [text, klass] = rubrik(rapport);
  const samma = (a: string[], b: string[]) => a.join("|") === b.join("|");
  const delar = korning.par.map((par, nr) => {
    const detaljer = rapport.filer.find((f) => samma(f.mappar, par.mappar));
    const verifierade = detaljer?.verifierade ?? [];
    return { par, detaljer, verifierade, filer: slutliga(rapport.rapporter[nr] ?? [], new Set(verifierade)) };
  });
  const alla = delar.flatMap(({ filer }) => filer);

  function rita({ par, detaljer, verifierade, filer }: (typeof delar)[number]): HTMLElement[] {
    // Papperskorgen hör till mapparna, så varje par läser sin egen.
    const ritare = new Rapportritare(handtag);
    const vantande = filer.filter((fil) => hannInte(fil.rapport, fil));
    const overifierade = filer.filter(overifierad);
    const misslyckade = filer.filter((fil) => !lyckades(fil) && !hannInte(fil.rapport, fil) && !overifierad(fil));
    const kanda = new Set(filer.map((fil) => fil.sokvag));
    const fran = verifierade.filter((sokvag) => !kanda.has(sokvag));
    const borttagna = (till: Till) =>
      (detaljer?.borttagna ?? []).flatMap(([sidan, mapp]) => (sidan === till ? [mapp] : []));
    return [
      ...(korning.par.length > 1 ? [el("h2", {}, par.mappar.join(t(" och ", " and ")))] : []),
      ...(par.besked ? [el("p", { className: par.titta ? "varning" : "" }, `${tt(par.besked)}.`)] : []),
      ritare.fel,
      ...(misslyckade.length > 0
        ? [
            el(
              "section",
              { className: "del misslyckade" },
              el("h3", {}, antal(misslyckade.length, t("fil gick inte att föra över", "file could not be transferred"), t("filer gick inte att föra över", "files could not be transferred"))),
              ...ritare.lista(misslyckade, "fel"),
            ),
          ]
        : []),
      ...overifieradeDel(overifierade, korning.pausad !== null),
      ...andrade(filer, detaljer, ritare),
      sida("kallan", par.mappar[0], filer, borttagna("kallan"), ritare),
      sida("malet", par.mappar[1], filer, borttagna("malet"), ritare),
      ...(fran.length > 0
        ? [
            utfallbar(
              [antal(fran.length, t("kopia från en tidigare körning är verifierad", "copy from an earlier run is verified"), t("kopior från en tidigare körning är verifierade", "copies from an earlier run are verified"))],
              false,
              () => radvis(fran, (sokvag) => el("li", {}, el("p", {}, sokvag))),
            ),
          ]
        : []),
      ...utelamnade(vantande, korning.pausad ? t("är kvar", "remain") : t("hann inte föras över", "not transferred in time")),
      ...meddelanden(rapport.rapporter[korning.par.indexOf(par)] ?? []),
    ];
  }

  return [
    [
      el(
        "p",
        { className: "tyst" },
        [
          t(`Började ${nar(korning.borjade)}`, `Started ${nar(korning.borjade)}`),
          ...(korning.klar ? [t(`klar ${nar(korning.klar)}`, `finished ${nar(korning.klar)}`)] : []),
          ...(rapport.profil ? [rapport.profil] : []),
        ].join(", "),
      ),
      el("h2", { className: klass }, text),
      ...(korning.pausad
        ? [
            el(
              "p",
              {},
              `${kvarAv(korning.pausad)}.`,
              fortsatt
                ? ""
                : rapport.schema === null
                  ? t(" Välj Fortsätt på startsidan när du vill.", " Choose Continue on the start page when you like.")
                  : t(" Välj Fortsätt på schemats sida när du vill.", " Choose Continue on the schedule's page when you like."),
            ),
          ]
        : []),
      siffror(korning.par, rapport.schema !== null),
      el("p", { className: "tyst" }, `${verifieradBetyder()} ${omPapperskorgen(alla)}`),
      ...delar.flatMap(rita),
    ],
    alla,
  ];
}

/** Det som väntade på användaren när körningen var klar. */
const vantar = (detaljer?: Schemafiler) =>
  (detaljer?.grupper ?? []).filter(({ antal }) => antal > 0).map((grupp) => byggGrupp(grupp));

/**
 * Filer som är ändrade, överst i rapporten: först det som väntar på
 * användaren, sedan filer som har ersatt en äldre version.
 */
function andrade(filer: Rapportfil[], detaljer: Schemafiler | undefined, ritare: Rapportritare): HTMLElement[] {
  const ersatta = filer.filter((fil) => fil.rapport.slag === "kopiering" && fil.ersatter && !fil.angrad && lyckades(fil));
  const vantande = vantar(detaljer);
  if (ersatta.length + vantande.length === 0) return [];
  return [
    el(
      "section",
      { className: `del andrade ${vantande.length > 0 ? "vantande" : ""}` },
      el("h3", {}, t("Ändrade filer", "Changed files")),
      ...(vantande.length > 0 ? [el("div", { className: "vantar" }, ...vantande)] : []),
      ...(ersatta.length > 0
        ? [
            el(
              "h4",
              { className: "ersatta" },
              antal(ersatta.length, t("fil ersatte en äldre version", "file replaced an older version"), t("filer ersatte en äldre version", "files replaced an older version")),
            ),
            el(
              "p",
              { className: "tyst" },
              t(
                "Den gamla versionen ligger i papperskorgen. Jämför versionerna visar båda sida vid sida.",
                "The old version is in the recycle bin. Compare the versions shows both side by side.",
              ),
            ),
            ...ritare.ersatta(ersatta),
          ]
        : []),
    ),
  ];
}
