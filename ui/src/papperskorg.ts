// Papperskorgen: flytta filer dit, se vad som ligger där, återställ och töm.
// Inget händer förrän användaren säger till, och det enda som raderas för gott
// är det som användaren har valt och bekräftat här.

import { filer, ram, utfor } from "./andring.js";
import * as api from "./api.js";
import type { Kopieringsrapport, Korgpost, Mappar, Rad, Till } from "./api.js";
import { alternativ, el, fraga, knapp } from "./dom.js";
import { dela, gruppera, mapptext, radvis, utfallbar } from "./grupper.js";
import { visaRapport } from "./rapporter.js";
import { klockslag, lyckades, sidklass, sidnamn } from "./kopieringsrapport.js";
import { valjMappIRuta } from "./mappval.js";
import { storlek } from "./resultat.js";
import { feltext, t, tal, tt } from "./sprak.js";
import { fragaOmTillat, papperskorgTillaten } from "./tillat.js";

/** Så många rader läggs till i taget. */
const RADER = 200;

const summa = (poster: { storlek: number }[]) => poster.reduce((hittills, post) => hittills + post.storlek, 0);

/** Papperskorgen, ritad med linjer i textens färg. */
export function korgikon(): SVGSVGElement {
  const rymd = "http://www.w3.org/2000/svg";
  const ikon = document.createElementNS(rymd, "svg");
  ikon.setAttribute("viewBox", "0 0 24 24");
  ikon.setAttribute("class", "korgikon");
  ikon.setAttribute("aria-hidden", "true");
  const linje = document.createElementNS(rymd, "path");
  linje.setAttribute("d", "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5");
  ikon.append(linje);
  return ikon;
}

/** Frågar om det behövs. Svarar nej om papperskorgen inte får användas. */
async function far(mappar: Mappar, sidor: Till[]): Promise<boolean> {
  const val = await api.kopieringsval(mappar);
  if (val.hinder) throw val.hinder;
  return papperskorgTillaten(val, sidor) || (await fragaOmTillat(mappar, sidor));
}

/** Filer i resultatet som användaren vill flytta, från en eller båda sidorna. */
export interface Flytt {
  par: number;
  mappar: Mappar;
  rader: Rad[];
  /** `till` är sidan som filen ligger på. */
  val: Slangd[];
  /** Om filen på en sida redan ligger i papperskorgen. */
  borta(rad: number, till: Till): boolean;
  /** Anropas med det som är flyttat. */
  klar(flyttade: Slangd[]): void;
  tillbaka(): void;
}

export interface Slangd {
  rad: number;
  till: Till;
}

const mittemot = (till: Till): Till => (till === "malet" ? "kallan" : "malet");

/** Visar vad som ska flyttas till papperskorgen, och flyttar det. */
export async function visaFlytt(plats: HTMLElement, flytt: Flytt): Promise<void> {
  const { mappar, rader } = flytt;
  const sidorna = (["kallan", "malet"] as const).filter((till) => flytt.val.some((v) => v.till === till));
  const valda = {
    kallan: new Set(flytt.val.filter((v) => v.till === "kallan").map((v) => v.rad)),
    malet: new Set(flytt.val.filter((v) => v.till === "malet").map((v) => v.rad)),
  };
  const version = (i: number, till: Till) => (till === "malet" ? rader[i]!.b : rader[i]!.a);
  const byte = (nummer: number[], till: Till) =>
    nummer.reduce((hittills, i) => hittills + (version(i, till)!.storlek ?? 0), 0);
  /** Om den andra sidan inte har filen på samma plats. */
  const ensam = (i: number, till: Till) =>
    version(i, mittemot(till)) === null || flytt.borta(i, mittemot(till));
  const flyttasBada = (i: number) => valda.kallan.has(i) && valda.malet.has(i);
  const oppna = new Set<string>();

  const yta = ram(
    plats,
    "flytt",
    t("Flytta till papperskorgen", "Move to the recycle bin"),
    knapp(t("Till resultatet", "Back to the result"), flytt.tillbaka, "bakat"),
  );
  const listor = el("div", { className: "plan" });
  const status = el("div", { className: "planstatus" });
  yta.append(listor, status);

  let korgar: [string, string] | null = null;

  function sida(till: Till): HTMLElement {
    const nummer = [...valda[till]];
    const andra = sidnamn(mittemot(till));
    const hoppaknapp = (dessa: number[], vad: string) => {
      const element = knapp(t("Hoppa över", "Skip"), () => {
        for (const i of dessa) valda[till].delete(i);
        rita();
      });
      element.ariaLabel = t(`Hoppa över ${vad}`, `Skip ${vad}`);
      return element;
    };
    const markning = (text: string) => el("span", { className: "varning" }, text);
    const filrad = (i: number) => {
      const namn = dela(version(i, till)!.sokvag)[1];
      return el(
        "li",
        {},
        el("p", {}, namn),
        ...(ensam(i, till)
          ? [markning(t(`Finns inte i ${andra}`, `Not in ${andra}`))]
          : flyttasBada(i)
            ? [markning(t(`Flyttas också från ${andra}`, `Also moved from ${andra}`))]
            : []),
        el("span", { className: "tyst" }, storlek(version(i, till)!.storlek ?? 0)),
        hoppaknapp([i], namn),
      );
    };
    const mapprad = ([mapp, dessa]: [string, number[]]) => {
      const n = dessa.filter((i) => ensam(i, till)).length;
      const nyckel = `${till} ${mapp}`;
      const element = utfallbar(
        [
          el("b", {}, mapptext(mapp)),
          el("span", { className: "tyst" }, `${filer(dessa.length)}, ${storlek(byte(dessa, till))}`),
          ...(n > 0 ? [markning(t(`${tal(n)} finns inte i ${andra}`, `${tal(n)} not in ${andra}`))] : []),
          hoppaknapp(dessa, mapptext(mapp)),
        ],
        oppna.has(nyckel),
        () => radvis(dessa, filrad),
        "mapp",
      );
      element.addEventListener("toggle", () => (element.open ? oppna.add(nyckel) : oppna.delete(nyckel)));
      return el("li", {}, element);
    };
    return el(
      "section",
      { className: `del ${sidklass(till)}` },
      el("h3", {}, t(`Från ${sidnamn(till)}`, `From ${sidnamn(till)}`)),
      el("p", { className: "tyst" }, till === "malet" ? mappar.b.sokvag : mappar.a.sokvag),
      el("p", {}, `${filer(nummer.length)}, ${storlek(byte(nummer, till))}`),
      ...radvis(gruppera(nummer, (i) => version(i, till)!.sokvag), mapprad),
    );
  }

  function rita(fel = ""): void {
    const kvar = sidorna.filter((till) => valda[till].size > 0);
    const antal = valda.kallan.size + valda.malet.size;
    // Filerna som efteråt inte finns på någon av sidorna.
    const sista = new Set(kvar.flatMap((till) => [...valda[till]].filter((i) => ensam(i, till) || flyttasBada(i))));
    const topp = yta.scrollTop;
    listor.replaceChildren(...kvar.map(sida));
    const flyttaknapp = knapp(
      t(`Flytta ${filer(antal)} till papperskorgen`, `Move ${filer(antal)} to the recycle bin`),
      () => void flytta(sista.size),
      "viktig",
    );
    flyttaknapp.disabled = antal === 0;
    const vart = korgar && kvar.map((till) => korgar![till === "malet" ? 1 : 0]);
    const korg = vart?.length ? [...new Set(vart)].join(t(" och ", " and ")) : t("papperskorgen", "the recycle bin");
    status.replaceChildren(
      ...(fel ? [el("p", { className: "fel", role: "alert" }, fel)] : []),
      el(
        "p",
        {},
        t(
          `Filerna flyttas till ${korg} och kan återställas därifrån. Inget raderas för gott.`,
          `The files are moved to ${korg} and can be restored from there. Nothing is permanently deleted.`,
        ),
      ),
      ...(sista.size > 0
        ? [
            el(
              "p",
              { className: "varning" },
              t(
                `Efter flytten finns ${filer(sista.size)} varken i Källa eller Mål på samma plats, utan bara i papperskorgen.`,
                `After the move, ${filer(sista.size)} will be in neither Source nor Target in the same place, only in the recycle bin.`,
              ),
            ),
          ]
        : []),
      el("div", { className: "knappar" }, knapp(t("Avbryt", "Cancel"), flytt.tillbaka), flyttaknapp),
    );
    yta.scrollTop = topp;
  }

  async function flytta(sista: number): Promise<void> {
    if (sista > 0) {
      const ja = await fraga(
        t(
          `Efter flytten finns ${filer(sista)} bara i papperskorgen. Vill du ändå flytta?`,
          `After the move, ${filer(sista)} will only be in the recycle bin. Do you still want to move?`,
        ),
        t("Flytta ändå", "Move anyway"),
        t("Avbryt", "Cancel"),
      );
      if (!ja) return;
    }
    // En sida i taget. Blir något fel på den första rörs inte den andra.
    for (const till of sidorna) {
      const nummer = [...valda[till]];
      if (nummer.length === 0) continue;
      const svar = await utfor(
        plats,
        t("Flyttar till papperskorgen", "Moving to the recycle bin"),
        nummer.map((i) => ({ sokvag: version(i, till)!.sokvag, storlek: version(i, till)!.storlek ?? 0 })),
        () => api.flyttaTillPapperskorgen(flytt.par, nummer.map((rad) => ({ rad, till }))),
      );
      if (typeof svar === "string") {
        plats.dataset["steg"] = "flytt";
        plats.replaceChildren(huvud, yta);
        rita(svar);
        return;
      }
      const flyttade = nummer.filter((_, nr) => svar.filer[nr] && lyckades(svar.filer[nr]!));
      for (const i of flyttade) valda[till].delete(i);
      flytt.klar(flyttade.map((rad) => ({ rad, till })));
      if (flyttade.length < nummer.length) {
        visaRapport(plats, svar, knapp(t("Till resultatet", "Back to the result"), flytt.tillbaka, "bakat"));
        return;
      }
    }
    flytt.tillbaka();
  }

  const huvud = plats.querySelector("header")!;
  rita();
  try {
    if (!(await far(mappar, sidorna))) {
      flytt.tillbaka();
      return;
    }
    korgar = (await api.kopieringsval(mappar)).korgar;
    rita();
  } catch (fel) {
    rita(feltext(fel));
  }
}

const orsaker = (): Record<Korgpost["orsak"], string> => ({
  vald: t("Vald av dig", "Chosen by you"),
  ersatt: t("Ersatt vid kopiering", "Replaced when copying"),
  raderad: t("Raderad på andra sidan", "Deleted on the other side"),
  angrad: t("Ångrad kopiering", "Undone copying"),
  bytt: t("Bytt mot en äldre", "Swapped for an older one"),
  halv: t("Halvfärdig kopia", "Unfinished copy"),
  felaktig: t("Kopia som inte stämde", "Copy that did not match"),
  okand: t("Okänt", "Unknown"),
});

/** Utan sekunder, så att listan blir lugnare. */
const minut = (tid: string | null) => (tid ? klockslag(tid).slice(0, 16) : "–");

/** Visar papperskorgen för två mappar. `andrat` anropas när filer är återställda. */
export async function visaPapperskorg(
  plats: HTMLElement,
  mappar: Mappar,
  tillbaka: HTMLElement,
  andrat: (rapport: Kopieringsrapport) => void,
  besked = "",
  fel = "",
): Promise<void> {
  const igen = (besked = "", fel = "") => void visaPapperskorg(plats, mappar, tillbaka, andrat, besked, fel);
  const yta = ram(plats, "laser", t("Papperskorgen", "Recycle bin"), tillbaka);
  yta.append(el("p", { className: "tyst", role: "status" }, t("Läser papperskorgen", "Reading the recycle bin")));
  let korg: api.Papperskorg;
  try {
    korg = await api.papperskorg(mappar);
  } catch (orsak) {
    yta.replaceChildren(el("p", { className: "fel", role: "alert" }, feltext(orsak)));
    return;
  }
  const { poster } = korg;
  const valda = new Set<number>();
  const allaNummer = poster.map((_, nr) => nr);
  const pa = (nummer: number[]) => nummer.map((nr) => poster[nr]!);
  const visaFel = (orsak: unknown) => {
    meddelande.className = "fel";
    meddelande.textContent = feltext(orsak);
  };
  const meddelande = el("p", { className: fel ? "fel" : "ok", role: "status" }, fel || besked);

  function sidkort(till: Till, nr: 0 | 1): HTMLElement {
    const har = poster.filter((post) => post.till === till);
    return el(
      "section",
      { className: `del ${sidklass(till)}` },
      el("h3", {}, sidnamn(till)),
      el("p", { className: "tyst" }, korg.platser[nr]),
      el("p", {}, `${filer(har.length)}, ${storlek(summa(har))}`),
      el(
        "div",
        { className: "lankar" },
        knapp(t("Visa mappen", "Show the folder"), () => void api.visaKorgmapp(korg.version, till).catch(visaFel), "lank"),
        knapp(t("Byt plats", "Change location"), () => void bytPlats(till, nr), "lank"),
      ),
    );
  }

  async function bytPlats(till: Till, nr: 0 | 1): Promise<void> {
    const val = await alternativ(
      t(
        `Var ska papperskorgen för ${sidnamn(till)} ligga? Den måste ligga på samma disk som filerna. Filer som redan ligger i papperskorgen flyttas inte, men visas fortfarande här.`,
        `Where should the recycle bin for ${sidnamn(till)} be? It must be on the same drive as the files. Files already in the recycle bin are not moved, but are still shown here.`,
      ),
      [
        [t("Den vanliga platsen", "The usual location"), "vanlig"],
        [t("Välj en mapp", "Choose a folder"), "egen"],
      ],
    );
    if (!val) return;
    const nu = korg.platser[nr].replace(/\\[^\\]*$/, "");
    const mapp = val === "egen" ? await valjMappIRuta(t("Papperskorgen ska ligga i", "Put the recycle bin in"), nu) : null;
    if (val === "egen" && !mapp) return;
    try {
      await api.valjKorgplats(mappar, till === "malet" ? "mal" : "kalla", mapp?.sokvag ?? null);
      igen(t("Papperskorgens plats är bytt.", "The location of the recycle bin has been changed."));
    } catch (orsak) {
      visaFel(orsak);
    }
  }

  const sok = el("input", {
    type: "search",
    placeholder: t("Sök fil eller mapp", "Search file or folder"),
    ariaLabel: t("Sök", "Search"),
  });
  const valjare = (namn: string, val: [varde: string, text: string][]) =>
    el("select", { ariaLabel: namn }, ...val.map(([value, text]) => el("option", { value }, text)));
  const sida = valjare(t("Sida", "Side"), [
    ["", t("Källa och Mål", "Source and Target")],
    ["kallan", sidnamn("kallan")],
    ["malet", sidnamn("malet")],
  ]);
  const orsak = valjare(t("Varför", "Why"), [["", t("Alla orsaker", "All reasons")], ...Object.entries(orsaker())]);
  const ordning = valjare(t("Ordning", "Order"), [
    ["flyttad", t("Senast flyttad först", "Last moved first")],
    ["mapp", t("Mapp och namn", "Folder and name")],
    ["storlek", t("Störst först", "Largest first")],
  ]);
  const tabell = el("tbody");
  const kryssaAlla = el("input", { type: "checkbox", ariaLabel: t("Välj alla i listan", "Select all in the list") });
  const fler = knapp("", visaFler, "lank");
  const tom = el("p", { className: "tyst" });
  const knappar = el("div", { className: "planstatus" });
  let visas: number[] = [];
  let ritade = 0;

  function rad(nr: number): HTMLElement {
    const post = poster[nr]!;
    const [mapp, namn] = dela(post.sokvag);
    const kryss = el("input", { type: "checkbox", checked: valda.has(nr), ariaLabel: post.sokvag });
    const element = el(
      "tr",
      { className: valda.has(nr) ? "vald" : "" },
      el("td", {}, kryss),
      el(
        "td",
        {},
        knapp(namn, () => void api.visaKorgfil(korg.version, nr).catch(visaFel), "lank"),
        el("p", { className: "tyst" }, mapptext(mapp)),
        ...(post.kan_bytas
          ? [
              el(
                "p",
                { className: "tyst bytbar" },
                t("Den nya versionen ligger på platsen.", "The new version is in its place."),
                " ",
                knapp(t("Byt tillbaka", "Swap back"), () => void bytTillbaka([nr])),
              ),
            ]
          : []),
      ),
      el("td", {}, el("span", { className: `sidmarke ${sidklass(post.till)}` }, sidnamn(post.till))),
      el("td", {}, orsaker()[post.orsak]),
      el("td", {}, minut(post.flyttad)),
      el("td", {}, minut(post.skapad)),
      el("td", {}, storlek(post.storlek)),
    );
    kryss.addEventListener("change", () => {
      if (kryss.checked) valda.add(nr);
      else valda.delete(nr);
      element.className = kryss.checked ? "vald" : "";
      ritaKnappar();
    });
    return element;
  }

  function visaFler(): void {
    tabell.append(...visas.slice(ritade, ritade + RADER).map(rad));
    ritade = Math.min(ritade + RADER, visas.length);
    fler.hidden = ritade === visas.length;
    const kvar = tal(visas.length - ritade);
    fler.textContent = t(`Visa fler, ${kvar} kvar`, `Show more, ${kvar} left`);
  }

  function ritaLista(): void {
    const text = sok.value.trim().toLowerCase();
    visas = allaNummer.filter((nr) => {
      const post = poster[nr]!;
      return (
        post.sokvag.toLowerCase().includes(text) &&
        (!sida.value || post.till === sida.value) &&
        (!orsak.value || post.orsak === orsak.value)
      );
    });
    visas.sort((x, y) => {
      const [a, b] = [poster[x]!, poster[y]!];
      if (ordning.value === "storlek" && a.storlek !== b.storlek) return b.storlek - a.storlek;
      const [f, s] = [a.flyttad ?? "", b.flyttad ?? ""];
      if (ordning.value === "flyttad" && f !== s) return f < s ? 1 : -1;
      return a.sokvag.localeCompare(b.sokvag, undefined, { numeric: true });
    });
    // Det som inte syns ska inte kunna raderas av misstag.
    const synliga = new Set(visas);
    for (const nr of valda) if (!synliga.has(nr)) valda.delete(nr);
    tabell.replaceChildren();
    ritade = 0;
    visaFler();
    tom.textContent =
      poster.length === 0
        ? t("Papperskorgen är tom.", "The recycle bin is empty.")
        : visas.length === 0
          ? t("Inga filer stämmer med sökningen.", "No files match the search.")
          : "";
    tom.hidden = visas.length > 0;
    tabellen.hidden = visas.length === 0;
    ritaKnappar();
  }

  function ritaKnappar(): void {
    kryssaAlla.checked = visas.length > 0 && valda.size === visas.length;
    kryssaAlla.indeterminate = valda.size > 0 && valda.size < visas.length;
    const nummer = [...valda];
    const med = (orsak: Korgpost["orsak"]) => nummer.filter((nr) => poster[nr]!.orsak === orsak).length;
    const [okanda, halva] = [med("okand"), med("halv") + med("felaktig")];
    const kanda = nummer.filter((nr) => !["okand", "halv", "felaktig"].includes(poster[nr]!.orsak));
    const gar = kanda.filter((nr) => !poster[nr]!.kan_bytas);
    const bytbara = kanda.filter((nr) => poster[nr]!.kan_bytas);
    const aterstall = knapp(
      t(`Återställ ${filer(gar.length)}`, `Restore ${filer(gar.length)}`),
      () => void aterstallFiler(gar),
      "viktig",
    );
    const byt =
      bytbara.length > 0
        ? [knapp(t(`Byt tillbaka ${filer(bytbara.length)}`, `Swap back ${filer(bytbara.length)}`), () => void bytTillbaka(bytbara))]
        : [];
    const radera = knapp(
      t(`Radera ${filer(nummer.length)} för gott`, `Delete ${filer(nummer.length)} permanently`),
      () => void raderaFiler(nummer),
      "farlig",
    );
    const toem = knapp(t("Töm papperskorgen…", "Empty the recycle bin…"), () => void tomKorgen(), "farlig");
    aterstall.disabled = gar.length === 0;
    radera.disabled = nummer.length === 0;
    toem.disabled = poster.length === 0;
    knappar.replaceChildren(
      ...(bytbara.length > 0
        ? [
            el(
              "p",
              { className: "tyst" },
              t(
                `${filer(bytbara.length)} ersattes vid en kopiering, och den nya versionen ligger på platsen. Välj Byt tillbaka om du vill ha den gamla.`,
                `${filer(bytbara.length)} replaced by a copy, and the new version is in its place. Choose Swap back if you want the old one.`,
              ),
            ),
          ]
        : []),
      ...(okanda > 0
        ? [
            el(
              "p",
              { className: "tyst" },
              t(
                `För ${filer(okanda)} går det inte att se var de låg förut. Flytta dem i Utforskaren om du vill behålla dem.`,
                `There is no record of where ${filer(okanda)} came from. Move them in File Explorer if you want to keep them.`,
              ),
            ),
          ]
        : []),
      ...(halva > 0
        ? [
            el(
              "p",
              { className: "tyst" },
              t(
                `${halva === 1 ? "1 halvfärdig eller felaktig kopia" : `${tal(halva)} halvfärdiga eller felaktiga kopior`} kan inte återställas. Originalen är orörda.`,
                `${halva === 1 ? "1 unfinished or faulty copy" : `${tal(halva)} unfinished or faulty copies`} cannot be restored. The originals are untouched.`,
              ),
            ),
          ]
        : []),
      el("div", { className: "knappar" }, aterstall, ...byt, radera, el("span", { className: "luft" }), toem),
    );
  }

  /** Gör något med filerna och visar listan igen, eller rapporten om något inte gick. */
  async function gor(rubrik: string, klart: string, nummer: number[], vad: typeof api.radera): Promise<void> {
    try {
      if (!(await far(mappar, [...new Set(pa(nummer).map((post) => post.till))]))) return;
    } catch (orsak) {
      visaFel(orsak);
      return;
    }
    // Rapporten har filerna i samma ordning som listan.
    nummer.sort((a, b) => a - b);
    const svar = await utfor(plats, rubrik, pa(nummer), () => vad(korg.version, nummer));
    if (typeof svar === "string") {
      igen("", svar);
      return;
    }
    andrat(svar);
    const klara = svar.filer.filter(lyckades).length;
    if (klara === svar.filer.length) igen(`✓ ${filer(klara)} ${klart}`);
    else visaRapport(plats, svar, knapp(t("Till papperskorgen", "Back to the recycle bin"), () => igen(), "bakat"));
  }

  const aterstallFiler = (nummer: number[]) =>
    gor(
      t("Återställer filer", "Restoring files"),
      t(`tillbaka på ${nummer.length === 1 ? "sin plats" : "sina platser"}.`, "put back in place."),
      nummer,
      api.aterstall,
    );

  async function bytTillbaka(nummer: number[]): Promise<void> {
    const en = nummer.length === 1;
    const ja = await fraga(
      t(
        `Byta tillbaka ${en ? dela(poster[nummer[0]!]!.sokvag)[1] : filer(nummer.length)}?\n${en ? "Den nya versionen flyttas till papperskorgen, och den gamla läggs" : "De nya versionerna flyttas till papperskorgen, och de gamla läggs"} tillbaka på sin plats. Inget raderas för gott.`,
        `Swap back ${en ? dela(poster[nummer[0]!]!.sokvag)[1] : filer(nummer.length)}?\nThe new version is moved to the recycle bin, and the old one is put back in its place. Nothing is permanently deleted.`,
      ),
      t("Byt tillbaka", "Swap back"),
      t("Låt vara", "Leave as is"),
    );
    if (ja) {
      await gor(
        t("Byter tillbaka filer", "Swapping back files"),
        en
          ? t("tillbaka på sin plats. Den nya versionen ligger i papperskorgen.", "put back in place. The new version is in the recycle bin.")
          : t("tillbaka på sina platser. De nya versionerna ligger i papperskorgen.", "put back in place. The new versions are in the recycle bin."),
        [...nummer],
        api.bytTillbaka,
      );
    }
  }

  async function raderaFiler(nummer: number[]): Promise<void> {
    const natverk = pa(nummer).some((post) => korg.platser[post.till === "malet" ? 1 : 0].startsWith("\\\\"));
    const text =
      t(
        `Radera ${filer(nummer.length)} (${storlek(summa(pa(nummer)))}) för gott? Det går inte att ångra.`,
        `Delete ${filer(nummer.length)} (${storlek(summa(pa(nummer)))}) permanently? This cannot be undone.`,
      ) +
      (natverk
        ? t(
            "\nNAS:en kan ha en egen papperskorg (#recycle). Då kan filerna hamna där och fortsätta ta plats tills den töms.",
            "\nThe NAS may have its own recycle bin (#recycle). The files can then end up there and take up space until it is emptied.",
          )
        : "");
    const ja = await fraga(text, t("Radera för gott", "Delete permanently"), t("Behåll filerna", "Keep the files"), "farlig");
    if (ja) {
      await gor(t("Raderar filer", "Deleting files"), nummer.length === 1 ? t("raderad för gott.", "permanently deleted.") : t("raderade för gott.", "permanently deleted."), nummer, api.radera);
    }
  }

  async function tomKorgen(): Promise<void> {
    const sidorna = (["kallan", "malet"] as const).map(
      (till) => [till, allaNummer.filter((nr) => poster[nr]!.till === till)] as const,
    );
    const fulla = sidorna.filter(([, nummer]) => nummer.length > 0);
    let nummer = fulla.length === 1 ? fulla[0]![1] : null;
    if (!nummer) {
      const text = (nr: number[]) => `${filer(nr.length)}, ${storlek(summa(pa(nr)))}`;
      const val = await alternativ<Till | "bada">(t("Vad vill du tömma?", "What do you want to empty?"), [
        ...fulla.map(([till, nr]): [string, Till] => [`${sidnamn(till)}: ${text(nr)}`, till]),
        [`${t("Båda", "Both")}: ${text(allaNummer)}`, "bada"],
      ]);
      if (!val) return;
      nummer = val === "bada" ? allaNummer : sidorna.find(([till]) => till === val)![1];
    }
    await raderaFiler([...nummer]);
  }

  const tabellen = el(
    "table",
    { className: "korgtabell" },
    el(
      "thead",
      {},
      el(
        "tr",
        {},
        el("th", {}, kryssaAlla),
        ...[
          t("Fil och ursprunglig mapp", "File and original folder"),
          t("Sida", "Side"),
          t("Varför", "Why"),
          t("Flyttad hit", "Moved here"),
          t("Skapad", "Created"),
          t("Storlek", "Size"),
        ].map((text) => el("th", {}, text)),
      ),
    ),
    tabell,
  );
  kryssaAlla.addEventListener("change", () => {
    valda.clear();
    if (kryssaAlla.checked) for (const nr of visas) valda.add(nr);
    for (const [n, element] of [...tabell.children].entries()) {
      const vald = valda.has(visas[n]!);
      element.className = vald ? "vald" : "";
      element.querySelector("input")!.checked = vald;
    }
    ritaKnappar();
  });
  sok.addEventListener("input", ritaLista);
  for (const val of [sida, orsak, ordning]) val.addEventListener("change", ritaLista);

  yta.replaceChildren(
    meddelande,
    el("div", { className: "korgsidor" }, sidkort("kallan", 0), sidkort("malet", 1)),
    ...korg.meddelanden.map((text) => el("p", { className: "varning" }, tt(text))),
    ...(korg.medfoljande > 0
      ? [
          el(
            "p",
            { className: "tyst" },
            t(
              `${tal(korg.medfoljande)} ${korg.medfoljande === 1 ? "dold Mac-fil ligger" : "dolda Mac-filer ligger"} också här. NAS:en flyttar dem ihop med filerna de hör till.`,
              `${tal(korg.medfoljande)} hidden Mac ${korg.medfoljande === 1 ? "file is" : "files are"} also here. The NAS moves them together with the files they belong to.`,
            ),
          ),
        ]
      : []),
    ...(korg.andra > 0
      ? [
          el(
            "p",
            { className: "tyst" },
            t(
              `${filer(korg.andra)} från andra mappar ligger också här. De visas när du öppnar papperskorgen för de mapparna, och rörs inte härifrån.`,
              `${filer(korg.andra)} from other folders are also here. They are shown when you open the recycle bin for those folders, and are not touched from here.`,
            ),
          ),
        ]
      : []),
    el("div", { className: "korgsok" }, sok, sida, orsak, ordning),
    tabellen,
    tom,
    fler,
    knappar,
  );
  ritaLista();
  plats.dataset["steg"] = "papperskorg";
}
