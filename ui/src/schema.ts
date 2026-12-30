// Scheman: när en profil körs av sig själv, vad som då får hända och hur det
// gick senast. En ruta på startsidan, en lista och en sida för varje schema.

import { filer, ram } from "./andring.js";
import * as api from "./api.js";
import type { Korning, Parkorning, Profil, Schema, Schemafiler, Schemaforlopp, Schemalista, Schemavy } from "./api.js";
import { alternativ, el, fraga, knapp } from "./dom.js";
import { handelser, kvarAv, nar, sammanfattning } from "./handelser.js";
import { visaKorning, visaRapport, type Andrat } from "./rapporter.js";
import { litetForlopp, snurra, stortForlopp, type Visare } from "./schemaforlopp.js";
import { visaFilerna } from "./schemafiler.js";
import { antal, feltext, t, tal, tt } from "./sprak.js";

const FORVALT: Schema = {
  id: "",
  namn: "",
  pa: true,
  dagar: [true, true, true, true, true, true, true],
  timme: 20,
  minut: 0,
  aven_stangt: true,
  kopiera: true,
  riktning: "till_malet",
  notis: true,
};

const dagnamn = () => [
  t("Mån", "Mon"),
  t("Tis", "Tue"),
  t("Ons", "Wed"),
  t("Tor", "Thu"),
  t("Fre", "Fri"),
  t("Lör", "Sat"),
  t("Sön", "Sun"),
];

/** Så många scheman får plats på startsidan. */
const PA_STARTSIDAN = 3;

/** Det som sidorna behöver veta om startsidan. */
export interface Omgivning {
  plats: HTMLElement;
  profiler: () => Profil[];
  /** Profilen som är öppen, om den är sparad. */
  oppen: () => string | null;
  /** Om den öppna profilen har ändringar som inte är sparade. */
  andrad: () => boolean;
  /** Visar sidorna för scheman. */
  visa: () => void;
  /** Visar startsidan. */
  hem: () => void;
  tillMapparna: () => HTMLElement;
  /** Jämför filerna som väntar i profilen, och visar en av dem. */
  oppnaVantande: (profil: string, filer: Schemafiler[], start: { par: number; sokvag: string }, tillbaka: () => void) => void;
  andrat: Andrat;
}

/** Om det finns filer att visa från körningen. */
const attVisa = (korning: Korning | null) =>
  (korning?.par ?? []).some((par) => par.okopierade > 0 || par.raderade > 0 || par.vantar > 0);

/** Vad som är kvar, om körningen är pausad. */
const pausen = (vy: Schemavy) => (vy.kors ? null : (vy.senaste?.pausad ?? null));

const behoverTittas = (vy: Schemavy) =>
  !vy.kors && !pausen(vy) && vy.senaste !== null && (!vy.senaste.klar || vy.senaste.par.some((par) => par.titta));

const tvasiffrig = (n: number) => String(n).padStart(2, "0");

const stor = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** "Mån–fre 12:30". */
function tidtext({ dagar, timme, minut }: Schema): string {
  const namnen = dagnamn();
  const valda = dagar.flatMap((vald, i) => (vald ? [i] : []));
  const [forsta = 0, sista = 0] = [valda[0], valda.at(-1)];
  const dagtext =
    valda.length === 7
      ? t("Alla dagar", "Every day")
      : valda.length > 2 && sista - forsta === valda.length - 1
        ? `${namnen[forsta]}–${namnen[sista]!.toLowerCase()}`
        : stor(valda.map((i) => namnen[i]!.toLowerCase()).join(", "));
  return `${dagtext} ${tvasiffrig(timme)}:${tvasiffrig(minut)}`;
}

type Metod = Schema["riktning"] | "jamfor";
const metoden = (schema: Schema): Metod => (schema.kopiera ? schema.riktning : "jamfor");

/** Märket och vad schemat gör. Samma ord överallt, så att de inte förväxlas. */
const metoder = (): Record<Metod, [marke: string, vad: string]> => ({
  till_malet: [t("Källa → Mål", "Source → Target"), t("Fyller på det som saknas i Mål", "Fills in what is missing in Target")],
  bada_hall: [t("Källa ⇄ Mål", "Source ⇄ Target"), t("För över nytt, ändringar och raderingar åt båda håll", "Transfers new files, changes and deletions both ways")],
  jamfor: [t("Jämför bara", "Compares only"), t("Kopierar inget", "Copies nothing")],
});

function market(metod: Metod): HTMLElement {
  const [text, vad] = metoder()[metod];
  return el("span", { className: `metod ${metod}`, title: vad }, text);
}

const vadtext = (schema: Schema) => metoder()[metoden(schema)][1];

const schemanamn = (schema: Schema) => schema.namn || tidtext(schema);

const nastatext = (vy: Schemavy) =>
  vy.kors
    ? t("Körs just nu", "Running now")
    : pausen(vy)
      ? t("Pausad", "Paused")
      : vy.nasta
        ? nar(vy.nasta)
        : t("Avstängt", "Turned off");

/** Det som väntar på användaren först, sedan det som körs härnäst. Avstängda sist. */
function ordnade(scheman: Schemavy[]): Schemavy[] {
  const nyckel = (vy: Schemavy) => `${vy.kors ? 0 : pausen(vy) || (behoverTittas(vy) && !vy.sedd) ? 1 : 2} ${vy.nasta ?? "~"}`;
  return [...scheman].sort((a, b) => (nyckel(a) < nyckel(b) ? -1 : 1));
}

function nyttSchema(om: Omgivning, bakat: () => void): void {
  void visaSchema(om, null, bakat);
}

/** Rutan på startsidan. Svaret visar hur långt schemat som körs har kommit. */
export function visaOversikt(ruta: HTMLElement, om: Omgivning, { scheman }: Schemalista): Visare["visa"] {
  const kors = scheman.filter((vy) => vy.kors).length;
  const liten = litetForlopp();
  const pa = scheman.filter((vy) => vy.schema.pa).length;
  const av = scheman.length - pa;
  const pausade = scheman.filter(pausen).length;
  const antal = [
    ...(pa > 0 ? [t(`${tal(pa)} ${pa === 1 ? "aktivt" : "aktiva"}`, `${tal(pa)} active`)] : []),
    ...(av > 0 ? [t(`${tal(av)} ${av === 1 ? "avstängt" : "avstängda"}`, `${tal(av)} turned off`)] : []),
  ].join(", ");
  const visas = ordnade(scheman.filter((vy) => vy.schema.pa || vy.kors || pausen(vy) || (behoverTittas(vy) && !vy.sedd))).slice(0, PA_STARTSIDAN);
  ruta.replaceChildren(
    el(
      "div",
      { className: "topp" },
      el("h2", {}, t("Scheman", "Schedules")),
      ...(kors > 0 ? [el("span", { className: "kors-nu" }, t(`${tal(kors)} körs just nu`, `${tal(kors)} running now`))] : []),
      ...(pausade > 0 ? [el("span", { className: "kors-nu pausad" }, t(`${tal(pausade)} ${pausade === 1 ? "pausad" : "pausade"}`, `${tal(pausade)} paused`))] : []),
      el("span", { className: "tyst" }, antal || t("Inga scheman än", "No schedules yet")),
      el("span", { className: "luft" }),
      knapp(t("Nytt schema", "New schedule"), () => nyttSchema(om, om.hem)),
      ...(scheman.length > 0 ? [knapp(t("Alla scheman", "All schedules"), () => void visaScheman(om))] : []),
    ),
    ...visas.map((vy) => {
      const titta = behoverTittas(vy) || pausen(vy) !== null;
      const { senaste } = vy;
      const oppna = () => void visaSchema(om, vy.schema.id, om.hem);
      const rad = el(
        "div",
        { className: vy.kors ? "schemarad kors klickbar" : "schemarad" },
        vy.kors ? snurra() : el("span", { className: titta ? "punkt varna" : "punkt" }),
        el(
          "span",
          {},
          el("b", {}, schemanamn(vy.schema)),
          " ",
          el("span", { className: "tyst" }, vy.profil),
          el("span", { className: "gor" }, market(metoden(vy.schema)), " ", el("span", { className: "tyst" }, vadtext(vy.schema))),
        ),
        vy.kors
          ? el("b", {}, nastatext(vy))
          : el("span", {}, vy.nasta && !pausen(vy) ? `${t("Nästa:", "Next:")} ${nastatext(vy)}` : nastatext(vy)),
        vy.kors
          ? liten.element
          : el(
              "span",
              { className: titta ? "varning" : "tyst" },
              senaste ? `${stor(nar(senaste.borjade))}: ${sammanfattning(senaste)}` : "",
            ),
        el(
          "span",
          { className: "lankar" },
          ...(pausen(vy) ? [knapp(t("Fortsätt", "Continue"), () => void visaSchema(om, vy.schema.id, om.hem, undefined, true))] : []),
          knapp(t("Öppna", "Open"), oppna, "lank"),
        ),
      );
      // Hela raden går att klicka på. Knappen sköter sitt eget klick.
      if (vy.kors) rad.addEventListener("click", ({ target }) => target instanceof HTMLButtonElement || oppna());
      return rad;
    }),
  );
  return liten.visa;
}

/** Alla scheman. */
export async function visaScheman(om: Omgivning): Promise<void> {
  om.visa();
  const yta = ram(om.plats, "scheman", t("Scheman", "Schedules"), om.tillMapparna());
  const fel = el("p", { className: "fel", role: "alert", hidden: true });
  const visaFel = (orsak: unknown) => {
    fel.textContent = orsak ? feltext(orsak) : "";
    fel.hidden = !orsak;
  };
  const varning = el("p", { className: "varning" });
  const tabell = el("div", { className: "schematabell" });
  const tillbaka = () => void visaScheman(om);
  yta.append(
    el(
      "div",
      { className: "topp" },
      el(
        "span",
        { className: "tyst" },
        t(
          "Du kan ha hur många scheman du vill, även flera för samma profil. De körs ett i taget.",
          "You can have as many schedules as you like, even several for the same profile. They run one at a time.",
        ),
      ),
      el("span", { className: "luft" }),
      knapp(t("Nytt schema", "New schedule"), () => nyttSchema(om, tillbaka), "viktig"),
    ),
    fel,
    varning,
    tabell,
  );

  let liten = litetForlopp();
  let ritat = "";
  const rad = (vy: Schemavy) => {
    const { schema, senaste } = vy;
    const pa = el("input", { type: "checkbox", className: "reglage", checked: schema.pa });
    pa.setAttribute("role", "switch");
    pa.setAttribute("aria-label", t(`${schemanamn(schema)} på`, `${schemanamn(schema)} on`));
    pa.addEventListener("change", () => {
      pa.disabled = true;
      void utfor(() => api.pausaSchema(schema.id, pa.checked));
    });
    return el(
      "div",
      { className: vy.kors ? "schemarad kors" : "schemarad" },
      pa,
      el("span", {}, el("b", {}, schemanamn(schema)), el("span", { className: "tyst" }, vy.profil)),
      el("span", {}, tidtext(schema), el("span", { className: "gor" }, market(metoden(schema))), el("span", { className: "tyst" }, vadtext(schema))),
      el("span", { className: vy.nasta || vy.kors ? "" : "tyst" }, stor(nastatext(vy))),
      vy.kors
        ? liten.element
        : senaste
        ? el(
            "span",
            { className: behoverTittas(vy) ? "varning" : "" },
            stor(nar(senaste.borjade)),
            el("span", { className: behoverTittas(vy) ? "" : "tyst" }, sammanfattning(senaste)),
          )
        : el("span", { className: "tyst" }, t("Inte körts än", "Not run yet")),
      el(
        "span",
        { className: "knappar" },
        vy.kors
          ? knapp(t("Stoppa", "Stop"), () => void api.stoppaSchema(schema.id, false).catch(visaFel))
          : knapp(pausen(vy) ? t("Fortsätt", "Continue") : t("Kör nu", "Run now"), () => {
              void api.korSchema(schema.id, "nej").catch(visaFel).then(hamta);
              setTimeout(() => void hamta(), 700);
            }),
        knapp(t("Ändra", "Change"), () => void visaSchema(om, schema.id, tillbaka)),
      ),
    );
  };

  function rita({ forlopp, ...lista }: Schemalista): void {
    // Rita bara om när något är nytt, så att ett klick aldrig missar sin knapp.
    const nytt = JSON.stringify(lista);
    if (nytt === ritat) return liten.visa(forlopp);
    ritat = nytt;
    liten = litetForlopp();
    liten.visa(forlopp);
    varning.textContent = lista.varning ? `${tt(lista.varning)}.` : "";
    varning.hidden = !lista.varning;
    tabell.replaceChildren(
      ...(lista.scheman.length === 0
        ? [el("p", {}, t("Inga scheman än.", "No schedules yet."))]
        : [
            el(
              "div",
              { className: "schemarad rubriker" },
              ...[t("På", "On"), t("Schema och profil", "Schedule and profile"), t("När och vad", "When and what"), t("Nästa körning", "Next run"), t("Senaste körningen", "Latest run"), ""].map(
                (text) => el("span", {}, text),
              ),
            ),
            ...ordnade(lista.scheman).map(rad),
          ]),
    );
  }

  async function utfor(gor: () => Promise<Schemalista>): Promise<void> {
    visaFel(null);
    try {
      rita(await gor());
    } catch (orsak) {
      visaFel(orsak);
      ritat = "";
      await api.scheman(true).then(rita).catch(visaFel);
    }
  }

  /** Följer en körning så länge sidan visas. */
  let foljer = false;
  async function hamta(): Promise<void> {
    if (foljer || !tabell.isConnected) return;
    foljer = true;
    let foljt = false;
    let varning: Schemalista["varning"] = null;
    try {
      while (tabell.isConnected) {
        const lista = await api.scheman(!foljt);
        foljt = true;
        if (!tabell.isConnected) return;
        varning ??= lista.varning;
        rita({ ...lista, varning });
        if (!lista.scheman.some((vy) => vy.kors)) return;
        await new Promise((klar) => setTimeout(klar, 2000));
      }
    } catch (orsak) {
      visaFel(orsak);
    } finally {
      foljer = false;
    }
  }

  await hamta();
}

/** Sidan för ett schema, eller för ett nytt om `id` saknas. */
export async function visaSchema(om: Omgivning, id: string | null, bakat: () => void, mall?: [Schema, string], fortsatt = false): Promise<void> {
  const profiler = om.profiler();
  om.visa();
  const yta = ram(
    om.plats,
    "schema",
    t("Nytt schema", "New schedule"),
    knapp(t("Tillbaka", "Back"), bakat, "bakat"),
  );
  const rubrik = om.plats.querySelector("h1")!;
  if (profiler.length === 0) {
    yta.append(
      el("p", {}, t("Spara en profil först. Ett schema hör till en sparad profil.", "Save a profile first. A schedule belongs to a saved profile.")),
    );
    return;
  }
  const fel = el("p", { className: "fel", role: "alert", hidden: true });
  const visaFel = (orsak: unknown) => {
    fel.textContent = orsak ? feltext(orsak) : "";
    fel.hidden = !orsak;
  };
  const status = el("section", { className: "del", id: "schemastatus", hidden: true });
  const val = el("form", { className: "schemaval" });
  yta.append(fel, status, val);

  const igen = () => void visaSchema(om, id, bakat);
  const tillSchemat = () => knapp(t("Till schemat", "Back to the schedule"), igen, "bakat");
  const mitt = (lista: Schemalista) => lista.scheman.find((vy) => vy.schema.id === id);
  /** Förloppet, så länge schemat körs. */
  let stort: Visare | null = null;

  /** `gamla` är rapporterna från en körning som inte har en egen rapport. */
  function parrad(par: Parkorning, gamla: string[]): HTMLElement {
    const { sparrade } = par;
    const rapportknapp = (tid: string, text: string) =>
      knapp(text, () => {
        void api
          .lasRapport(tid)
          .then((last) => visaRapport(om.plats, last, tillSchemat(), [], om.andrat))
          .catch(visaFel);
      }, "lank");
    return el(
      "li",
      { className: "schemapar" },
      el("p", { className: "tyst" }, par.mappar.join(t(" och ", " and "))),
      ...(par.besked ? [el("p", { className: par.titta ? "varning" : "" }, `${tt(par.besked)}.`)] : []),
      el(
        "p",
        {},
        [
          ...handelser([par], true),
          ...(par.okopierade ? [t(`${tal(par.okopierade)} finns bara på en sida`, `${tal(par.okopierade)} on one side only`)] : []),
        ].join(" · "),
      ),
      ...(sparrade
        ? [el("p", {}, t(`${filer(sparrade)} väntar på ditt val.`, `${filer(sparrade)} waiting for your choice.`))]
        : []),
      el(
        "div",
        { className: "lankar" },
        ...gamla.flatMap((tid, nr) => rapportknapp(tid, t("Visa rapporten", "Show the report") + (nr > 0 ? ` ${nr + 1}` : ""))),
      ),
    );
  }

  function ritaStatus(vy: Schemavy, forlopp: Schemaforlopp | null): void {
    // Medan schemat körs ändras bara siffrorna, så att knappen är kvar.
    if (vy.kors && stort) return stort.visa(forlopp);
    stort = vy.kors ? stortForlopp() : null;
    stort?.visa(forlopp);
    status.classList.toggle("kors", vy.kors);
    const { schema, senaste } = vy;
    const knappar = el("div", { className: "knappar" });
    const raderade = (senaste?.par ?? []).reduce((summa, par) => summa + (par.sparrade > 0 ? (par.sparrade_raderade ?? 0) : 0), 0);
    const sparrade = vy.kors ? 0 : (senaste?.par ?? []).reduce((summa, par) => summa + par.sparrade, 0);
    const paus = pausen(vy);
    const rapport = senaste && !vy.kors && senaste.id ? [knapp(t("Visa rapporten", "Show the report"), () => void visaKorning(om.plats, senaste.id, tillSchemat(), om.andrat))] : [];
    const avpa = knapp(schema.pa ? t("Stäng av schemat", "Turn off the schedule") : t("Slå på schemat", "Turn on the schedule"), () => void sattPa(!schema.pa));
    if (vy.kors) {
      const sluta = (text: string, pausar: boolean) =>
        knapp(text, () => {
          for (const k of knappar.querySelectorAll("button")) k.disabled = true;
          void api.stoppaSchema(schema.id, pausar).catch(visaFel);
        });
      knappar.append(sluta(t("Pausa körningen", "Pause the run"), true), sluta(t("Stoppa körningen", "Stop the run"), false));
    } else if (paus) {
      knappar.append(
        avpa,
        knapp(t("Stoppa körningen", "Stop the run"), () => void avslutaPausad()),
        ...rapport,
        knapp(t("Fortsätt", "Continue"), () => void korNu("nej"), "viktig"),
      );
    } else {
      knappar.append(
        avpa,
        ...rapport,
        ...(sparrade > 0 ? [knapp(raderade > 0 ? t("Välj vad som ska hända", "Choose what to do") : t("Kopiera ändå", "Copy anyway"), () => void korAnda(sparrade, raderade))] : []),
        ...(attVisa(senaste) ? [knapp(t("Visa filerna", "Show the files"), () => void visaFiler(vy))] : []),
        knapp(t("Kör nu", "Run now"), () => void korNu("nej")),
      );
    }
    status.hidden = false;
    status.replaceChildren(
      el(
        "h3",
        {},
        ...(vy.kors ? [snurra()] : []),
        vy.kors
          ? t("Schemat körs just nu", "The schedule is running now")
          : paus
            ? t("Körningen är pausad", "The run is paused")
            : vy.nasta
              ? `${t("Nästa körning:", "Next run:")} ${nar(vy.nasta)}`
              : t("Schemat är avstängt", "The schedule is turned off"),
      ),
      ...(paus
        ? [
            el("p", {}, el("b", {}, `${kvarAv(paus)}.`)),
            el(
              "p",
              { className: "tyst" },
              t(
                `Pausades ${nar(paus.nar)}. Den fortsätter först när du väljer det, även om datorn startas om. Schemats nästa tid hoppas över så länge.`,
                `Paused ${nar(paus.nar)}. It continues only when you choose to, even if the computer is restarted. The schedule's next times are skipped until then.`,
              ),
            ),
          ]
        : []),
      el("p", { className: "gor" }, market(metoden(schema)), " ", vadtext(schema)),
      ...(stort ? [stort.element] : []),
      ...(senaste && !vy.kors
        ? [
            el("p", {}, [`${t("Senaste körningen:", "Latest run:")} ${nar(senaste.borjade)}`, sammanfattning(senaste, !paus)].filter(Boolean).join(". ") + "."),
            el("ul", { className: "filer" }, ...senaste.par.map((par) => parrad(par, senaste.id ? [] : (par.rapporter ?? [])))),
          ]
        : []),
      knappar,
    );
    if (senaste?.klar && !vy.sedd) void api.schemaSett(schema.id);
  }

  async function visaFiler(vy: Schemavy): Promise<void> {
    try {
      const par = await api.schematsFiler(vy.schema.id);
      visaFilerna(om.plats, par, {
        rubrik: schemanamn(vy.schema),
        nar: vy.senaste ? nar(vy.senaste.borjade) : "",
        tillbaka: tillSchemat(),
        oppna: (nr, sokvag) =>
          om.oppnaVantande(vy.profil, par, { par: nr, sokvag }, () => {
            om.visa();
            void visaFiler(vy);
          }),
      });
    } catch (orsak) {
      visaFel(orsak);
    }
  }

  /** Följer en körning tills den är klar, så länge sidan visas. */
  async function folj(): Promise<void> {
    while (status.isConnected) {
      const lista = await api.scheman(false);
      const vy = mitt(lista);
      if (!status.isConnected || !vy) return;
      ritaStatus(vy, lista.forlopp);
      if (!vy.kors) return;
      await new Promise((klar) => setTimeout(klar, 1000));
    }
  }

  async function korNu(anda: api.Anda): Promise<void> {
    if (id === null) return;
    visaFel(null);
    for (const element of status.querySelectorAll("button")) element.disabled = true;
    const korning = api.korSchema(id, anda).catch(visaFel);
    // Ge körningen tid att börja, så att läget inte läses för tidigt.
    await Promise.race([korning, new Promise((klar) => setTimeout(klar, 700))]);
    await folj().catch(visaFel);
  }

  async function korAnda(antal: number, raderade: number): Promise<void> {
    const sedan = t(
      "Mapparna jämförs först igen, och spärren gäller nästa gång som vanligt.",
      "The folders are compared again first, and the safeguard applies next time as usual.",
    );
    if (raderade === 0) {
      const ja = await fraga(
        `${t(
          `Schemat stoppades eftersom något var ovanligt. Kopiera ungefär ${filer(antal)} ändå?`,
          `The schedule stopped because something was unusual. Copy about ${filer(antal)} anyway?`,
        )}\n${sedan}`,
        t("Kopiera ändå", "Copy anyway"),
        t("Avbryt", "Cancel"),
      );
      if (ja) await korNu("kopiera");
      return;
    }
    const val = await alternativ(
      `${t(
        `${filer(raderade)} är raderade på ena sidan. Vad ska hända med dem på den andra?`,
        `${filer(raderade)} are deleted on one side. What should happen to them on the other?`,
      )} ${sedan}`,
      [
        [t("Kopiera tillbaka de raderade", "Copy the deleted ones back"), "kopiera"],
        [t("Lägg dem i papperskorgen på den andra sidan också", "Move them to the recycle bin on the other side too"), "rensa"],
      ] as [string, "kopiera" | "rensa"][],
      true,
    );
    if (val) await korNu(val);
  }

  async function avslutaPausad(): Promise<void> {
    if (id === null) return;
    const ja = await fraga(
      t(
        "Stoppa den pausade körningen?\nDet som är klart finns kvar. Resten tas nästa gång schemat körs.",
        "Stop the paused run?\nWhat is done is kept. The rest is done the next time the schedule runs.",
      ),
      t("Stoppa körningen", "Stop the run"),
      t("Låt den vara pausad", "Keep it paused"),
    );
    if (!ja) return;
    await api.stoppaSchema(id, false).catch(visaFel);
    await folj().catch(visaFel);
  }

  async function sattPa(pa: boolean): Promise<void> {
    if (id === null) return;
    visaFel(null);
    try {
      const lista = await api.pausaSchema(id, pa);
      const vy = mitt(lista);
      if (!vy) return;
      nu.pa = pa;
      sparat.pa = pa;
      ritaStatus(vy, lista.forlopp);
      visaSparat();
    } catch (orsak) {
      visaFel(orsak);
    }
  }

  // Formuläret
  let nu: Schema = structuredClone(mall?.[0] ?? FORVALT);
  let profil = mall?.[1] ?? om.oppen() ?? profiler[0]!.namn;
  /** Som det senast sparades. */
  let sparat = nu;
  let sparatI = "";
  let kvittens = false;
  let visaSparat = () => {};

  const arAndrat = () => id === null || sparatI !== profil || JSON.stringify(sparat) !== JSON.stringify(nu);

  async function spara(): Promise<void> {
    visaFel(null);
    try {
      const [nytt, lista] = await api.sparaSchema(profil, nu);
      id = nytt;
      const vy = mitt(lista);
      if (!vy) return;
      sattSparat(vy);
      kvittens = true;
      ritaStatus(vy, lista.forlopp);
      visaSparat();
      if (lista.varning) visaFel(`${tt(lista.varning)}.`);
    } catch (orsak) {
      visaFel(orsak);
    }
  }

  function sattSparat(vy: Schemavy): void {
    nu = structuredClone(vy.schema);
    sparat = structuredClone(vy.schema);
    sparatI = profil = vy.profil;
    rubrik.textContent = schemanamn(vy.schema);
  }

  function ritaVal(): void {
    const kryss = (text: string, pa: boolean, andra: (pa: boolean) => void) => {
      const ruta = el("input", { type: "checkbox", checked: pa });
      ruta.addEventListener("change", () => andra(ruta.checked));
      return el("label", { className: "rad" }, ruta, text);
    };
    const radio = <T>(namn: string, nuvarande: T, alternativen: [T, string, string][], andra: (val: T) => void) =>
      alternativen.map(([varde, text, forklaring]) => {
        const ruta = el("input", { type: "radio", name: namn, checked: varde === nuvarande });
        ruta.addEventListener("change", () => andra(varde));
        return el(
          "label",
          { className: "rad" },
          ruta,
          el("span", {}, text, ...(forklaring ? [el("span", { className: "tyst" }, forklaring)] : [])),
        );
      });
    // Egna listor, eftersom ett tidsfält visar AM och PM på en del datorer.
    const valjare = (namn: string, tal: number[], nuvarande: number, andra: (vald: number) => void) => {
      const lista = el(
        "select",
        { ariaLabel: namn },
        ...tal.map((n) => el("option", { value: String(n), selected: n === nuvarande }, tvasiffrig(n))),
      );
      lista.addEventListener("change", () => andra(Number(lista.value)));
      return lista;
    };
    const timmar = Array.from({ length: 24 }, (_, n) => n);
    const minuter = Array.from({ length: 60 }, (_, n) => n);

    const namn = el("input", { type: "text", id: "schemanamn", value: nu.namn, maxLength: 80 });
    namn.addEventListener("input", () => (nu.namn = namn.value.trim()));
    const profilval = el(
      "select",
      { id: "schemaprofil" },
      ...profiler.map((p) => el("option", { value: p.namn, selected: p.namn === profil }, p.namn)),
    );
    const omProfilen = el("div", {});
    const visaProfilen = () => {
      const vald = profiler.find((p) => p.namn === profil);
      const mitt = profil;
      const rader = (vald?.par ?? []).map((par) => {
        const rad = el("p", { className: "tyst" }, [par.a.sokvag, par.b.sokvag].join(t(" och ", " and ")));
        void api.kopieringsval(par).then(({ pa, papperskorg, natverk }) => {
          if (mitt !== profil || !nu.kopiera) return;
          if (pa && natverk.every((sida) => sida.pa)) {
            if (papperskorg || nu.riktning !== "bada_hall") return;
            rad.after(
              el(
                "p",
                { className: "varning" },
                t(
                  "Tillåt papperskorgen är inte ikryssat för mapparna. Tills du kryssar i det på startsidan kopieras bara nya filer, och ändringar och raderingar väntar på dig.",
                  "Allow the recycle bin is not ticked for the folders. Until you tick it on the start page, only new files are copied, and changes and deletions wait for you.",
                ),
              ),
            );
            return;
          }
          rad.after(
            el(
              "p",
              { className: "varning" },
              t(
                "Kopiering är inte tillåten mellan mapparna. De jämförs bara, tills du kryssar i Tillåt kopiering på startsidan.",
                "Copying is not allowed between the folders. They are only compared until you tick Allow copying on the start page.",
              ),
            ),
          );
        }, visaFel);
        return rad;
      });
      omProfilen.replaceChildren(
        ...rader,
        ...(profil === om.oppen() && om.andrad()
          ? [
              el(
                "p",
                { className: "varning" },
                t("Profilen har ändringar som inte är sparade. Schemat använder den sparade profilen.", "The profile has unsaved changes. The schedule uses the saved profile."),
              ),
            ]
          : []),
      );
    };
    profilval.addEventListener("change", () => {
      profil = profilval.value;
      visaProfilen();
    });
    visaProfilen();

    const sparr = el("p", { className: "tyst" });
    const visaSparr = () => {
      const texter: Record<Metod, string> = {
        till_malet: t(
          "Filer och mappar som saknas i Mål kopieras dit, och varje kopia verifieras. Inget ersätts eller raderas. Det som bara finns i Mål får vara kvar. En fil som du raderar i Mål kopieras dit igen, så länge den finns i Källa. Filer som skiljer visas och väntar på dig. Körningen stoppas om en mapp saknas, om Källa är tom, eller om Mål har blivit tomt sedan förra gången.",
          "Files and folders missing in Target are copied there, and every copy is verified. Nothing is replaced or deleted. What is only in Target stays. A file you delete in Target is copied there again as long as it is in Source. Files that differ are shown and wait for you. The run stops if a folder is missing, if Source is empty, or if Target has become empty since last time.",
        ),
        bada_hall: t(
          "Nya filer kopieras till den andra sidan, och en ändrad fil ersätter den gamla där. Raderar du en fil på ena sidan tas den bort på den andra också. Det som ersätts eller tas bort hamnar alltid i papperskorgen. Är en fil ändrad på båda sidor, eller raderad på ena och ändrad på andra, väntar den på dig. Första körningen kopierar bara det som saknas. Körningen stoppas om en mapp saknas eller är tom, eller om mer än 200 filer och mer än en femtedel har försvunnit från en sida.",
          "New files are copied to the other side, and a changed file replaces the old one there. If you delete a file on one side, it is removed from the other too. What is replaced or removed always goes to the recycle bin. If a file has changed on both sides, or is deleted on one and changed on the other, it waits for you. The first run only copies what is missing. The run stops if a folder is missing or empty, or if more than 200 files and more than a fifth have disappeared from one side.",
        ),
        jamfor: t("Skillnaderna räknas och visas. Inget ändras.", "The differences are counted and shown. Nothing is changed."),
      };
      sparr.textContent = texter[metoden(nu)];
    };
    const metodval = (["till_malet", "bada_hall", "jamfor"] as Metod[]).map((metod) => {
      const ruta = el("input", { type: "radio", name: "metod", value: metod, checked: metod === metoden(nu) });
      ruta.addEventListener("change", () => {
        nu.kopiera = metod !== "jamfor";
        if (metod !== "jamfor") nu.riktning = metod;
        visaSparr();
        visaProfilen();
      });
      return el("label", { className: "rad" }, ruta, el("span", { className: "gor" }, market(metod), " ", metoder()[metod][1]));
    });
    visaSparr();

    const kvitto = el("p", { className: "ok", role: "status" });
    const spar = el("button", { type: "submit", className: "viktig" });
    const radera = knapp(t("Radera schemat", "Delete the schedule"), () => void raderaSchemat());
    const duplicera = knapp(t("Duplicera", "Duplicate"), () => {
      const kopia = structuredClone(sparat);
      void visaSchema(om, null, bakat, [{ ...kopia, id: "", namn: "", pa: true }, sparatI]);
    });
    visaSparat = () => {
      const andrat = arAndrat();
      if (andrat) kvittens = false;
      spar.textContent = andrat ? t("Spara schemat", "Save the schedule") : t("Klar", "Done");
      kvitto.textContent = !kvittens
        ? ""
        : nu.pa
          ? t("✓ Schemat är sparat och påslaget", "✓ The schedule is saved and turned on")
          : t("✓ Schemat är sparat men avstängt", "✓ The schedule is saved but turned off");
      kvitto.hidden = !kvittens;
      radera.hidden = duplicera.hidden = id === null;
      duplicera.disabled = andrat;
      namn.placeholder = tidtext(nu);
    };
    val.oninput = val.onchange = () => visaSparat();
    val.onsubmit = (handelse) => {
      handelse.preventDefault();
      if (!arAndrat()) return bakat();
      spar.disabled = true;
      void spara().finally(() => (spar.disabled = false));
    };
    val.replaceChildren(
      el(
        "div",
        { className: "schemafalt" },
        el("label", {}, t("Namn (valfritt)", "Name (optional)"), namn),
        el("label", {}, t("Profil", "Profile"), profilval),
      ),
      omProfilen,
      el("h3", {}, t("När", "When")),
      el(
        "div",
        { className: "dagar" },
        ...dagnamn().map((namn, i) => kryss(namn, nu.dagar[i]!, (pa) => (nu.dagar[i] = pa))),
        el(
          "span",
          { className: "rad" },
          t("kl.", "at"),
          valjare(t("Timme", "Hour"), timmar, nu.timme, (vald) => (nu.timme = vald)),
          ":",
          valjare(t("Minut", "Minute"), minuter, nu.minut, (vald) => (nu.minut = vald)),
        ),
      ),
      ...radio(
        "stangt",
        nu.aven_stangt,
        [
          [true, t("Även när Pixynk är stängt", "Even when Pixynk is closed"), t("Windows startar Pixynk i bakgrunden när du är inloggad. Fönstret öppnas bara om du behöver titta på något.", "Windows starts Pixynk in the background while you are signed in. The window opens only if something needs your attention.")],
          [false, t("Bara när Pixynk är öppet", "Only when Pixynk is open"), t("Är Pixynk stängt vid den tiden hoppas körningen över.", "If Pixynk is closed at that time, the run is skipped.")],
        ],
        (vald) => (nu.aven_stangt = vald),
      ),
      el(
        "p",
        { className: "tyst" },
        t(
          "Datorn väcks aldrig. Var den i strömsparläge körs schemat en gång när den har vaknat.",
          "The computer is never woken. If it was asleep, the schedule runs once after it wakes.",
        ),
      ),
      el("h3", {}, t("Vad", "What")),
      ...metodval,
      sparr,
      el("h3", {}, t("Notis", "Notification")),
      kryss(t("Visa i en notis i Windows hur körningen går", "Show the progress in a Windows notification"), nu.notis, (pa) => (nu.notis = pa)),
      el("div", { className: "planstatus" }, kvitto, el("div", { className: "knappar" }, radera, duplicera, el("span", { className: "luft" }), spar)),
    );
    visaSparat();
  }

  async function raderaSchemat(): Promise<void> {
    if (id === null) return;
    const ja = await fraga(
      t(
        `Radera schemat ${schemanamn(sparat)}? Dina bilder och profilen påverkas inte.`,
        `Delete the schedule ${schemanamn(sparat)}? Your pictures and the profile are not affected.`,
      ),
      t("Radera schemat", "Delete the schedule"),
      t("Behåll", "Keep"),
    );
    if (!ja) return;
    try {
      await api.raderaSchema(id);
      bakat();
    } catch (orsak) {
      visaFel(orsak);
    }
  }

  try {
    if (id !== null) {
      const lista = await api.scheman(false);
      const vy = mitt(lista);
      if (!vy) return bakat();
      sattSparat(vy);
      ritaStatus(vy, lista.forlopp);
      ritaVal();
      if (fortsatt && pausen(vy)) await korNu("nej");
      else if (vy.kors) await folj();
    } else {
      ritaVal();
    }
  } catch (orsak) {
    visaFel(orsak);
  }
}
