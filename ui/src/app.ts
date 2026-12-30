import { ram } from "./andring.js";
import * as api from "./api.js";
import type { Mappar, Parresultat, Pausad, Profil, Schemafiler, Schemaforlopp } from "./api.js";
import { alternativ, el, fraga, hamta, knapp } from "./dom.js";
import { kvarAvKopiering, nar } from "./handelser.js";
import { foljJamforelsen, visaLage } from "./jamforelse.js";
import { fortsattKopiering, visaKopiering } from "./kopiering.js";
import { valjMappIRuta } from "./mappval.js";
import { visaFlytt, visaPapperskorg } from "./papperskorg.js";
import { visaHjalp } from "./hjalp.js";
import { visaKorning, visaRapport, visaRapporter, type Andrat } from "./rapporter.js";
import { mappnamn } from "./resultat.js";
import { visaOversikt, type Omgivning } from "./schema.js";
import { byggTillat } from "./tillat.js";
import { bytSprak, feltext, sparatSprak, sprak, t, type Sprak } from "./sprak.js";
import { byggTrad } from "./trad.js";
import { visaVerifiering } from "./verifiering.js";
import { byggVy, type Fonster, type Vy } from "./vy.js";

const lista = hamta("profiler", HTMLSelectElement);
const namn = hamta("namn", HTMLInputElement);
const filter = hamta("filter", HTMLTextAreaElement);
const parlista = hamta("par", HTMLElement);
const meddelande = hamta("meddelande", HTMLElement);
const schemaruta = hamta("scheman", HTMLElement);
const pausruta = hamta("pausat", HTMLElement);
const sparaKnapp = hamta("spara", HTMLButtonElement);
const taBortKnapp = hamta("ta-bort", HTMLButtonElement);
const jamforKnapp = hamta("jamfor", HTMLButtonElement);
const installningar = hamta("installningar", HTMLFieldSetElement);
const forlopp = hamta("forlopp", HTMLElement);
const stapel = forlopp.querySelector("progress")!;
const fot = hamta("fot", HTMLElement);
const filterruta = hamta("filterruta", HTMLDialogElement);
const forloppText = hamta("forlopp-text", HTMLElement);
const avbrytKnapp = hamta("avbryt", HTMLButtonElement);
const pausaKnapp = hamta("pausa", HTMLButtonElement);
const resultatvy = hamta("resultatvy", HTMLElement);
const kopieringsvy = hamta("kopieringsvy", HTMLElement);
const sprakval = hamta("sprak", HTMLSelectElement);
const visaResultatKnapp = hamta("visa-resultat", HTMLButtonElement);

let tomProfil: Profil;
let sparade: Profil[] = [];
let profil: Profil;
/** Namnet som profilen är sparad under, eller null om den är ny. */
let sparadSom: string | null = null;
let version = "";
/** Bygger om resultatvyn på det valda språket. */
let byggOmVy = () => {};
/** Om användaren har pausat jämförelsen som pågår. */
let pausar = false;
/** Resultatvyn, om det finns ett resultat. */
let vy: Vy | null = null;

function kopia<T>(varde: T): T {
  return structuredClone(varde);
}

function tomtPar(): Mappar {
  return { a: { sokvag: "", volym: null }, b: { sokvag: "", volym: null }, urval: {} };
}

function nyProfil(): Profil {
  return { ...kopia(tomProfil), par: [tomtPar()] };
}

function urtext(p: Profil): string {
  const urval = (par: Mappar) => Object.entries(par.urval).sort(([a], [b]) => (a < b ? -1 : 1));
  return JSON.stringify([
    p.namn,
    p.filter,
    p.par.map((par) => [par.a.sokvag, par.b.sokvag, urval(par)]),
  ]);
}

function arAndrad(): boolean {
  const fore = sparade.find((p) => p.namn === sparadSom) ?? nyProfil();
  return urtext(fore) !== urtext(profil);
}

function visaMeddelande(text: string, fel = false): void {
  meddelande.textContent = text;
  meddelande.className = fel ? "fel" : "tyst";
}

function uppdateraKnappar(): void {
  const komplett = profil.par.length > 0 && profil.par.every((p) => p.a.sokvag && p.b.sokvag);
  jamforKnapp.disabled = !komplett;
  sparaKnapp.disabled = !komplett || !arAndrad();
  taBortKnapp.disabled = sparadSom === null;
}

function andrad(): void {
  visaMeddelande("");
  uppdateraKnappar();
}

function visaVy(nu: "mappar" | "resultat" | "kopiering"): void {
  resultatvy.hidden = nu !== "resultat";
  kopieringsvy.hidden = nu !== "kopiering";
  document.body.dataset["vy"] = nu;
  // Då fungerar piltangenterna direkt.
  if (nu === "resultat") resultatvy.querySelector<HTMLElement>(".lista")?.focus();
  if (nu === "mappar") {
    visaResultatKnapp.focus();
    void hamtaScheman();
    void hamtaPausade();
    if (inaktuellt) visaPar();
    else for (const uppdatera of kopieringsrutor) uppdatera();
  }
}

/** Om filer kan ha kopierats eller flyttats sedan mappträden lästes. */
let inaktuellt = false;

/** Uppdaterar rutorna, eftersom valet också går att göra i resultatet. */
let kopieringsrutor: (() => void)[] = [];

function kopieringsruta(par: Mappar): HTMLElement {
  const { element, uppdatera } = byggTillat(par);
  kopieringsrutor.push(uppdatera);
  return element;
}

function glomResultat(): void {
  byggOmVy = () => {};
  vy = null;
  resultatvy.replaceChildren();
  visaResultatKnapp.hidden = true;
}

/** Ett resultat får aldrig stå kvar bredvid andra val än dem det gäller. */
function valAndrade(): void {
  const hadeResultat = resultatvy.hasChildNodes();
  glomResultat();
  andrad();
  if (hadeResultat) {
    visaMeddelande(
      t(
        "Valen är ändrade. Jämför igen för att få ett nytt resultat.",
        "The selections have changed. Compare again to get a new result.",
      ),
    );
  };
}

function visaLista(): void {
  lista.replaceChildren(
    el("option", { value: "" }, t("Ny profil", "New profile")),
    ...sparade.map((p) => el("option", { value: `p${p.namn}` }, p.namn)),
  );
  lista.value = sparadSom === null ? "" : `p${sparadSom}`;
}

function mappknapp(par: Mappar, sida: "a" | "b"): HTMLElement {
  const mapp = par[sida];
  const valj = knapp(
    mapp.sokvag ? t("Byt mapp", "Change folder") : t("Välj mapp", "Select folder"),
    () => void byt(),
  );
  valj.dataset["sida"] = sida;

  async function byt(): Promise<void> {
    const vald = await (sida === "a"
      ? valjMappIRuta(t("Välj Källa", "Select Source"), mapp.sokvag)
      : valjMappIRuta(t("Välj Mål", "Select Target"), mapp.sokvag));
    if (!vald) return;
    const hadeUrval = Object.keys(par.urval).length > 0;
    par[sida] = vald;
    par.urval = {};
    visaPar();
    valAndrade();
    if (hadeUrval) {
      visaMeddelande(
        t(
          "Mappen är bytt, så alla undermappar är valda igen.",
          "The folder has changed, so all subfolders are selected again.",
        ),
      );
    };
  }

  return el(
    "div",
    { className: "sida" },
    el("h2", { className: sida === "a" ? "kalla" : "mal" }, sida === "a" ? t("Källa", "Source") : t("Mål", "Target")),
    el(
      "div",
      { className: "stig" },
      el("p", { className: mapp.sokvag ? "vald" : "tyst" }, mapp.sokvag || t("Ingen mapp vald", "No folder selected")),
      valj,
    ),
  );
}

function parkort(par: Mappar): HTMLElement {
  const kort = el(
    "section",
    { className: "kort" },
    el("div", { className: "sidor" }, mappknapp(par, "a"), mappknapp(par, "b")),
  );
  if (par.a.sokvag && par.b.sokvag) kort.append(byggTrad(profil, par, valAndrade));
  // Fyller ut de två ytorna så långt som fönstret räcker.
  const under = el("div", { className: "sida under" });
  if (par.a.sokvag && par.b.sokvag) {
    under.append(kopieringsruta(par));
  }
  if (profil.par.length > 1) {
    under.append(
      knapp(t("Ta bort från profilen", "Remove from the profile"), () => {
        profil.par = profil.par.filter((p) => p !== par);
        visaPar();
        valAndrade();
      }),
    );
  } else if (!par.a.sokvag || !par.b.sokvag) {
    under.append(
      el(
        "p",
        { className: "tyst" },
        t(
          "Undermapparna visas här när både källa och mål är valda.",
          "The subfolders are shown here when both Source and Target are selected.",
        ),
      ),
    );
  }
  kort.append(el("div", { className: "sidor vaxer" }, under, el("div", { className: "sida under" })));
  return kort;
}

function oppnaPapperskorgen(par: Mappar, tillbaka: HTMLElement): void {
  inaktuellt = true;
  visaVy("kopiering");
  void visaPapperskorg(kopieringsvy, par, tillbaka, andrat.aterstallt);
}

/** Med flera par får användaren välja vilket. */
async function valjPar(tomt: string, vilket: string): Promise<Mappar | null> {
  const valda = profil.par.filter((par) => par.a.sokvag && par.b.sokvag);
  if (valda.length === 0) {
    visaMeddelande(tomt);
    return null;
  }
  const nr =
    valda.length === 1
      ? "0"
      : await alternativ(
          vilket,
          valda.map((par, i): [string, string] => [mappnamn(par), String(i)]),
          true,
        );
  return nr === null ? null : valda[Number(nr)]!;
}

const tillMapparna = () => knapp(t("Till mapparna", "Back to folders"), () => visaVy("mappar"), "bakat");

async function valjPapperskorg(): Promise<void> {
  const par = await valjPar(
    t(
      "Välj källa och mål först. Papperskorgen hör till mapparna.",
      "Select Source and Target first. The recycle bin belongs to the folders.",
    ),
    t("Vilka mappars papperskorg vill du öppna?", "Which folders' recycle bin do you want to open?"),
  );
  if (par) oppnaPapperskorgen(par, tillMapparna());
}

/** Det som är ändrat från en rapport syns i resultatet också. */
const andrat: Andrat = {
  angrat: (angring, kopiering) => vy?.angrat(angring, kopiering),
  aterstallt: (rapport) => vy?.aterstallt(rapport),
};

const schemaomgivning: Omgivning = {
  plats: kopieringsvy,
  profiler: () => sparade,
  oppen: () => sparadSom,
  andrad: arAndrad,
  visa() {
    inaktuellt = true;
    visaVy("kopiering");
  },
  hem: () => visaVy("mappar"),
  tillMapparna: () => tillMapparna(),
  oppnaVantande: (...val) => void jamforVantande(...val),
  andrat,
};

/** Jämför bara filerna som väntar i ett schema, och visar en av dem sida vid sida. */
async function jamforVantande(
  profilnamn: string,
  filer: Schemafiler[],
  start: { par: number; sokvag: string },
  tillbaka: () => void,
): Promise<void> {
  const sparad = sparade.find((p) => p.namn === profilnamn);
  // Bara paren med filer som väntar, och vilka filer det är.
  const valda = filer.flatMap(({ mappar: [a, b], grupper }, nr) => {
    const par = sparad?.par.find((p) => p.a.sokvag === a && p.b.sokvag === b);
    const platser = grupper.flatMap((grupp) => grupp.filer.flatMap(({ kalla, mal }) => [...new Set([kalla, mal])]));
    return par && platser.length > 0 ? [{ nr, par, platser: platser.filter((plats) => plats !== null) }] : [];
  });
  const forsta = valda.findIndex(({ nr }) => nr === start.par);
  const bakat = () => knapp(t("Till filerna som väntar", "Back to the waiting files"), tillbaka, "bakat");
  const visaFel = (text: string) =>
    ram(kopieringsvy, "fel", t("Filer som väntar", "Files waiting"), bakat()).append(
      el("p", { className: "fel", role: "alert" }, text),
    );
  if (!sparad || forsta < 0) {
    visaFel(t("Mapparna finns inte längre i profilen.", "The folders are no longer in the profile."));
    return;
  }
  const jamford = { ...kopia(sparad), par: valda.map(({ par }) => kopia(par)) };
  glomResultat();
  visaVy("kopiering");
  try {
    const svar = await foljJamforelsen(
      kopieringsvy,
      t("Filer som väntar", "Files waiting"),
      t("Bara filerna som väntar jämförs.", "Only the waiting files are compared."),
      () => api.jamfor(jamford, valda.map(({ platser }) => platser)),
    );
    if (svar.every(({ utfall }) => utfall === "avbruten")) return tillbaka();
    visaResultat(jamford, svar, {
      tillbaka,
      jamforIgen: () => void jamforVantande(profilnamn, filer, start, tillbaka),
      start: { par: forsta, sokvag: start.sokvag, tillbaka: t("Till filerna som väntar", "Back to the waiting files") },
    });
  } catch (orsak) {
    visaFel(feltext(orsak));
  }
}

/** Jämförelser och kopieringar som är pausade, överst på startsidan. */
function visaPausade(pausade: Pausad[]): void {
  pausruta.hidden = pausade.length === 0;
  pausruta.replaceChildren(
    ...pausade.map((pausad) => {
      const { id, profil: den, kopiering } = pausad;
      const vad = kopiering ? t("Kopieringen är pausad", "The copying is paused") : t("Jämförelsen är pausad", "The comparison is paused");
      const kvar = kopiering ? kvarAvKopiering(kopiering) : "";
      return el(
        "div",
        { className: "pausrad" },
        el(
          "span",
          {},
          el("b", {}, vad),
          " ",
          el("span", { className: "tyst" }, [den.namn, kvar, t(`sedan ${nar(pausad.nar)}`, `since ${nar(pausad.nar)}`)].filter(Boolean).join(", ")),
          el("span", { className: "tyst stig" }, den.par.map(mappnamn).join(", ")),
        ),
        el(
          "span",
          { className: "knappar" },
          knapp(t("Stoppa", "Stop"), () => void stoppaPausat(pausad)),
          knapp(t("Fortsätt", "Continue"), () => void (kopiering ? fortsattPausad(id) : fortsattJamfora(den)), "viktig"),
        ),
      );
    }),
  );
}

async function hamtaPausade(): Promise<void> {
  await api.pausat().then(visaPausade, (orsak: unknown) => visaMeddelande(feltext(orsak), true));
}

async function stoppaPausat({ id, kopiering }: Pausad): Promise<void> {
  const ja = await fraga(
    kopiering
      ? t(
          "Stoppa den pausade kopieringen?\nDet som är kopierat finns kvar, och rapporten står under Tidigare rapporter. Resten kopieras inte.",
          "Stop the paused copying?\nWhat is copied is kept, and the report is under Earlier reports. The rest is not copied.",
        )
      : t("Stoppa den pausade jämförelsen?", "Stop the paused comparison?"),
    t("Stoppa", "Stop"),
    t("Låt den vara pausad", "Keep it paused"),
  );
  if (ja) await api.stoppaPausat(id).then(visaPausade, (orsak: unknown) => visaMeddelande(feltext(orsak), true));
}

function fortsattPausad(id: string): void {
  schemaomgivning.visa();
  void fortsattKopiering(kopieringsvy, id, { tillbaka: tillMapparna, knappar: () => [], andrat });
}

async function fortsattJamfora(pausad: Profil): Promise<void> {
  if (arAndrad() && !(await farKasta())) return;
  visaProfil(pausad, sparade.some((p) => p.namn === pausad.namn) ? pausad.namn : null);
  await jamfor();
}

/** Rapporten som användaren har klickat fram från en notis. */
function visaRapporten(id: string): void {
  schemaomgivning.visa();
  void visaKorning(kopieringsvy, id, tillMapparna(), andrat);
}

let visadeScheman = "";
let visaForlopp: (forlopp: Schemaforlopp | null) => void = () => {};
/** Om ett schema kördes när det senast hämtades. */
let nagotKors = false;

/** Visar hur det har gått för schemana. Ett fel syns när ett schema öppnas. */
async function hamtaScheman(): Promise<void> {
  try {
    const { forlopp, ...lista } = await api.scheman(false);
    nagotKors = lista.scheman.some((vy) => vy.kors);
    // Rita bara om när något är nytt, så att ett klick aldrig missar sin knapp.
    const nytt = JSON.stringify([lista, sprak(), new Date().getDate()]);
    if (nytt !== visadeScheman) visaForlopp = visaOversikt(schemaruta, schemaomgivning, { ...lista, forlopp });
    visadeScheman = nytt;
    visaForlopp(forlopp);
    schemaruta.hidden = false;
  } catch {
    schemaruta.hidden = true;
  }
}

/** Läser läget ofta medan ett schema körs, och annars då och då. */
async function foljScheman(): Promise<never> {
  for (;;) {
    await new Promise((klar) => setTimeout(klar, nagotKors ? 1000 : 5000));
    if (document.body.dataset["vy"] === "mappar") await hamtaScheman();
  }
}

async function verifiera(): Promise<void> {
  const par = await valjPar(
    t("Välj Källa och Mål först.", "Select Source and Target first."),
    t("Vilka mappar vill du verifiera?", "Which folders do you want to verify?"),
  );
  if (!par) return;
  visaVy("kopiering");
  void visaVerifiering(kopieringsvy, kopia(profil), profil.par.indexOf(par), {
    tillbaka: tillMapparna,
    jamfor() {
      visaVy("mappar");
      void jamfor();
    },
  });
}

function visaPar(): void {
  inaktuellt = false;
  kopieringsrutor = [];
  parlista.replaceChildren(...profil.par.map(parkort));
}

function visaProfil(ny: Profil, som: string | null): void {
  profil = kopia(ny);
  sparadSom = som;
  namn.value = profil.namn;
  filter.value = profil.filter.join("\n");
  glomResultat();
  visaLista();
  visaPar();
  andrad();
}

/** Frågar när profilen har ändringar som inte är sparade. */
function farKasta(): Promise<boolean> {
  return fraga(
    t("Ändringarna i profilen är inte sparade.", "The changes to the profile are not saved."),
    t("Kasta ändringarna", "Discard changes"),
    t("Fortsätt ändra", "Keep editing"),
  );
}

async function bytProfil(): Promise<void> {
  const valt = lista.value;
  lista.value = sparadSom === null ? "" : `p${sparadSom}`;
  if (arAndrad() && !(await farKasta())) return;
  const ny = sparade.find((p) => `p${p.namn}` === valt);
  visaProfil(ny ?? nyProfil(), ny?.namn ?? null);
}

async function spara(): Promise<void> {
  try {
    const nytt = profil.namn.trim();
    sparade = await api.spara(profil, sparadSom);
    profil.namn = nytt;
    namn.value = nytt;
    sparadSom = nytt;
    visaLista();
    uppdateraKnappar();
    visaMeddelande(t("Profilen är sparad.", "The profile is saved."));
    void hamtaScheman();
  } catch (fel) {
    visaMeddelande(feltext(fel), true);
  }
}

async function taBort(): Promise<void> {
  if (sparadSom === null) return;
  const { scheman } = await api.scheman(false);
  const antal = scheman.filter((vy) => vy.profil === sparadSom).length;
  const text = [
    t(
      `Ta bort profilen ${sparadSom}? Dina bilder och mappar påverkas inte.`,
      `Delete the profile ${sparadSom}? Your pictures and folders are not affected.`,
    ),
    ...(antal > 0
      ? [
          t(
            antal === 1 ? "Profilen har ett schema, som också tas bort." : `Profilen har ${antal} scheman, som också tas bort.`,
            antal === 1 ? "The profile has a schedule, which is also deleted." : `The profile has ${antal} schedules, which are also deleted.`,
          ),
        ]
      : []),
  ].join("\n");
  if (!(await fraga(text, t("Ta bort profilen", "Delete profile"), t("Behåll", "Keep")))) return;
  try {
    sparade = await api.taBort(sparadSom);
    visaProfil(nyProfil(), null);
    visaMeddelande(t("Profilen är borttagen.", "The profile is deleted."));
    void hamtaScheman();
  } catch (fel) {
    visaMeddelande(feltext(fel), true);
  }
}

/** Visar ett resultat, och bygger om det när språket byts. */
function visaResultat(
  jamford: Profil,
  svar: Parresultat[],
  fonster: Pick<Fonster, "tillbaka" | "jamforIgen" | "start">,
): void {
  const tillbaka = () => visaVy("resultat");
  const { jamforIgen } = fonster;
  byggOmVy = () => {
    vy = byggVy(resultatvy, jamford, svar, {
      ...fonster,
      kopiera(uppdrag) {
        inaktuellt = true;
        visaKopiering(kopieringsvy, { ...uppdrag, tillbaka, jamforIgen, andrat });
        visaVy("kopiering");
      },
      flytta(flytt) {
        inaktuellt = true;
        visaVy("kopiering");
        void visaFlytt(kopieringsvy, { ...flytt, tillbaka });
      },
      papperskorg(par) {
        oppnaPapperskorgen(
          jamford.par[par]!,
          knapp(t("Till resultatet", "Back to the result"), tillbaka, "bakat"),
        );
      },
      visaRapport(rapport) {
        inaktuellt = true;
        visaRapport(kopieringsvy, rapport, knapp(t("Till resultatet", "Back to the result"), tillbaka, "bakat"), [], andrat);
        visaVy("kopiering");
      },
    });
  };
  byggOmVy();
  visaResultatKnapp.hidden = fonster.start !== undefined;
  visaVy("resultat");
}

async function jamfor(): Promise<void> {
  const jamford = kopia(profil);
  installningar.disabled = true;
  forlopp.hidden = false;
  fot.hidden = true;
  for (const k of [avbrytKnapp, pausaKnapp]) k.disabled = false;
  glomResultat();
  visaMeddelande("");
  pausar = false;
  const sluta = visaLage(stapel, forloppText);
  try {
    const svar = await api.jamfor(jamford);
    if (pausar && svar.some(({ utfall }) => utfall === "avbruten")) return;
    visaResultat(jamford, svar, {
      tillbaka: () => visaVy("mappar"),
      jamforIgen() {
        visaVy("mappar");
        void jamfor();
      },
    });
  } catch (fel) {
    visaMeddelande(feltext(fel), true);
  } finally {
    sluta();
    installningar.disabled = false;
    forlopp.hidden = true;
    fot.hidden = false;
    void hamtaPausade();
  }
}

function koppla(): void {
  namn.addEventListener("input", () => {
    profil.namn = namn.value;
    andrad();
  });
  filter.addEventListener("change", () => {
    profil.filter = filter.value
      .split("\n")
      .map((rad) => rad.trim())
      .filter((rad) => rad !== "");
    visaPar();
    valAndrade();
  });
  hamta("standardfilter", HTMLButtonElement).addEventListener("click", () => {
    filter.value = tomProfil.filter.join("\n");
    filter.dispatchEvent(new Event("change"));
  });
  hamta("visa-filter", HTMLButtonElement).addEventListener("click", () => filterruta.showModal());
  hamta("stang-filter", HTMLButtonElement).addEventListener("click", () => filterruta.close());
  hamta("fler", HTMLButtonElement).addEventListener("click", () => {
    profil.par.push(tomtPar());
    visaPar();
    valAndrade();
  });
  lista.addEventListener("change", () => void bytProfil());
  sprakval.addEventListener("change", () => {
    localStorage.setItem("sprak", sprakval.value);
    visaSprak(sprakval.value as Sprak);
    visaMeddelande("");
    visaLista();
    visaPar();
    byggOmVy();
    void hamtaScheman();
    void hamtaPausade();
  });
  sparaKnapp.addEventListener("click", () => void spara());
  taBortKnapp.addEventListener("click", () => void taBort());
  jamforKnapp.addEventListener("click", () => void jamfor());
  visaResultatKnapp.addEventListener("click", () => visaVy("resultat"));
  hamta("verifiera", HTMLButtonElement).addEventListener("click", () => void verifiera());
  hamta("visa-papperskorg", HTMLButtonElement).addEventListener("click", () => void valjPapperskorg());
  hamta("visa-rapporter", HTMLButtonElement).addEventListener("click", () => {
    inaktuellt = true;
    void visaRapporter(
      kopieringsvy,
      () => visaVy("mappar"),
      andrat,
    );
    visaVy("kopiering");
  });
  hamta("visa-hjalp", HTMLButtonElement).addEventListener("click", () => {
    visaHjalp(kopieringsvy, () => visaVy("mappar"), version);
    visaVy("kopiering");
  });
  for (const k of [avbrytKnapp, pausaKnapp]) {
    k.addEventListener("click", () => {
      pausar = k === pausaKnapp;
      for (const annan of [avbrytKnapp, pausaKnapp]) annan.disabled = true;
      void api.avbryt(pausar);
    });
  }
  // Skickas av programmet när användaren klickar på en notis.
  window.addEventListener("visakorning", (handelse) => visaRapporten((handelse as CustomEvent<string>).detail));
}

function visaSprak(nytt: Sprak): void {
  bytSprak(nytt);
  // Notiserna kan visas när fönstret är stängt. Går det inte är de på svenska.
  void api.valjSprak(nytt).catch(() => {});
  sprakval.value = sprak();
  hamta("version", HTMLElement).textContent = `Version ${version}`;
}

async function starta(): Promise<void> {
  const svar = await api.start();
  tomProfil = svar.ny_profil;
  version = svar.version;
  visaSprak(sparatSprak());
  let fel = "";
  try {
    sparade = await api.profiler();
  } catch (orsak) {
    fel = feltext(orsak);
  }
  const forsta = sparade[0];
  visaProfil(forsta ?? nyProfil(), forsta?.namn ?? null);
  koppla();
  await Promise.all([hamtaScheman(), hamtaPausade()]);
  void foljScheman();
  if (svar.visa) visaRapporten(svar.visa);
  if (fel) visaMeddelande(fel, true);
  document.body.dataset["klar"] = "ja";
}

void starta();
