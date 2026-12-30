// Det enda stället som pratar med Rust. Fönstret når aldrig filer direkt.

import type { Sprak, Text } from "./sprak.js";

export type { Text };

declare global {
  interface Window {
    __TAURI__: {
      core: {
        invoke<T>(kommando: string, varden?: Record<string, unknown>): Promise<T>;
      };
    };
  }
}

export interface Mapp {
  sokvag: string;
  volym: number | null;
}

export interface Mappar {
  a: Mapp;
  b: Mapp;
  urval: Record<string, boolean>;
}

export interface Profil {
  namn: string;
  par: Mappar[];
  filter: string[];
  /** Ändras inte när profilen sparas. */
  scheman?: Schema[];
}

export interface Plats {
  namn: string;
  sokvag: string;
}

/** Där mappväljaren börjar första gången, och genvägar till andra platser. */
export interface Mappstart {
  sokvag: string;
  genvagar: { namn: Text; sokvag: string }[];
}

export interface Visning {
  sokvag: string;
  upp: string | null;
  mappar: Plats[];
}

export interface Gren {
  nyckel: string;
  namn: string;
  a: string[];
  b: string[];
}

export interface Grenar {
  mappar: Gren[];
  fel_a: Text | null;
  fel_b: Text | null;
}

export interface Lage {
  par: number;
  antal_par: number;
  text: Text;
  /** Hur långt jämförelsen av filer har kommit, i tusendelar. */
  andel: number | null;
}

export interface Sidsumma {
  antal: number;
  storlek: number;
  bortvalda: number;
  dolda: { monster: string; filer: number; mappar: number; namn: string[]; ofullstandigt: boolean }[];
  antal_olasta: number;
  olasta: { sokvag: string; orsak: Text }[];
  antal_orimlig_tid: number;
  orimlig_tid: string[];
}

/** En fil, eller en tom mapp. Mappen har ingen storlek. */
export interface Version {
  sokvag: string;
  bild: boolean;
  storlek: number | null;
  andrad: string | null;
  fotodatum: Text | null;
  kamera: string | null;
  matt: string | null;
}

export type Kategori =
  | "fotodatum_pa_en_sida"
  | "innehall"
  | "gar_inte_att_bedoma"
  | "bildinformation"
  | "datum"
  | "bara_pa_a"
  | "bara_pa_b"
  | "lika";

/** Två filer som ser likadana ut, i kort form. Källan står först. */
export interface Lika {
  sokvag: string;
  storlek: number;
  andrad: [string | null, string | null];
  bild: [boolean, boolean];
  /** Namnet i målet, om det skrivs på ett annat sätt. */
  sokvag_b?: string;
  nekas?: Text;
}

export interface Rad {
  kategori: Kategori;
  granska: boolean;
  vad: Text | null;
  varningar: Text[];
  bast: "a" | "b" | null;
  forslag: Text | null;
  /** Varför raden inte kan markeras för kopiering. */
  nekas: Text | null;
  a: Version | null;
  b: Version | null;
  /** Om det är en mapp utan filer. Den kopieras genom att den skapas. */
  mapp?: true;
  /** Mappen som filen ligger i finns inte på den andra sidan. */
  mappen_saknas?: true;
}

/** Åt vilket håll en markerad fil ska kopieras. */
export type Till = "malet" | "kallan";

/** Pekar ut en fil i det senaste resultatet. */
export interface Filplats {
  par: number;
  rad: number;
  b: boolean;
}

/** Något som står i bilderna. `kamera` är det som bara gäller fotograferingen. */
export interface Uppgift {
  namn: Text;
  a: Text | null;
  b: Text | null;
  kamera: boolean;
}

/** Vad som skiljer mellan två bilder, och ställena att ringa in. */
export interface Beskrivning {
  rader: Text[];
  /** Delar av bildens bredd och höjd. `r` är en del av bredden. */
  stallen: { x: number; y: number; r: number }[];
}

type Mangdnamn =
  | "bara_datum"
  | "bara_bildinformation"
  | "innehall"
  | "okand_bilddata"
  | "kunde_inte_lasas"
  | "bara_pa_a"
  | "bara_pa_b"
  | "krockar"
  | "okanda";

export interface Sammanfattning {
  ser_likadana_ut: number;
  bara_datum: number;
  bara_bildinformation: number;
  innehall: number;
  okand_bilddata: number;
  kunde_inte_lasas: number;
  bara_pa_a: number;
  bara_pa_b: number;
  krockar: number;
  okanda: number;
  rader: Rad[];
  samlingar: { b: boolean; mapp: string; antal: number; storlek: number; mappen_saknas: boolean }[];
  /** Byte i källan och i målet för varje kategori. */
  mangder: Record<Mangdnamn, [number, number]>;
  /** Mappar utan filer som bara finns på den ena sidan. */
  tomma_pa_a: number;
  tomma_pa_b: number;
  a: Sidsumma;
  b: Sidsumma;
}

export type Utfall = "avbruten" | { gick_inte: Text } | { klar: Sammanfattning };

export interface Parresultat {
  varningar: Text[];
  utfall: Utfall;
}

/** Vad användaren har tillåtit mellan två mappar. */
export interface Kopieringsval {
  pa: boolean;
  /** Om filer får flyttas till papperskorgen, återställas och raderas där. */
  papperskorg: boolean;
  /** Var papperskorgen för källan och för målet ligger. */
  korgar: [string, string] | null;
  /** Varför kopiering inte går att slå på. */
  hinder: Text | null;
  /** Mapparna på nätverket, som var och en måste tillåtas för sig. */
  natverk: { sida: "kalla" | "mal"; sokvag: string; pa: boolean }[];
}

/** Något som gör att inget kopieras. */
export interface Hinder {
  sokvag: string | null;
  orsak: Text;
}

/** En fil i en rapport. `utfall` saknas om den aldrig kontrollerades. */
export interface Kopieradfil {
  sokvag: string;
  till: Till;
  storlek: number;
  ersatter: boolean;
  /** Platsen som en flyttad fil hade förut, i äldre rapporter. */
  fran: string | null;
  mapp: boolean;
  /**
   * `undanlagd` är var i papperskorgen den ersatta eller flyttade filen ligger.
   * Med `summa` går kopian att ångra. En överförd fil är `overifierad` om
   * användaren stoppade innan kopian var kontrollerad.
   */
  utfall: { fel: Text | null; undanlagd: string | null; summa: string | null; overifierad?: true } | null;
}

/** Vad en rapport handlar om. */
export type Slag = "kopiering" | "papperskorg" | "angring" | "aterstallning" | "radering" | "omflytt";

export interface Kopieringsrapport {
  tid: string;
  kalla: string;
  mal: string;
  lage: "klar" | "avbruten" | "ofullstandig";
  slag: Slag;
  /** Tiden för kopieringen som ångras. */
  av: string | null;
  /** Numren på filerna som är ångrade efteråt. */
  angrade: number[];
  filer: Kopieradfil[];
  meddelanden: Text[];
}

/** `stoppad` betyder att inget har ändrats. */
export type Kopieringssvar = { klar: Kopieringsrapport } | { stoppad: Hinder[] };

export interface Kopierat {
  svar: Kopieringssvar;
  /** Pekar ut rapporten över allt, om kopieringen har varit pausad. */
  korning: string | null;
  pausad: boolean;
}

/** En fil i planen för en kopiering. */
export interface Planpost {
  sokvag: string;
  till: Till;
  fil: { storlek: number };
  /** Filen som ersätts. */
  ersatter: unknown;
  mapp: boolean;
}

/** Det som är kvar av en pausad kopiering, efter en ny jämförelse. */
export interface Fortsattning {
  /** Tom om inget är kvar att kopiera. */
  plan: Planpost[];
  mappar: [string, string];
  korning: string;
}

/** En vanlig jämförelse eller kopiering som användaren har pausat. */
export interface Pausad {
  id: string;
  profil: Profil;
  nar: string;
  /** Saknas om det var jämförelsen som pausades. */
  kopiering: { filer: number; byte: number; overifierade?: string[]; verifiera_byte?: number } | null;
}

/** En fil i papperskorgen. */
export interface Korgpost {
  till: Till;
  /** Platsen som filen hade i den jämförda mappen. */
  sokvag: string;
  orsak: "vald" | "ersatt" | "raderad" | "angrad" | "bytt" | "halv" | "felaktig" | "okand";
  flyttad: string | null;
  skapad: string | null;
  storlek: number;
  /** Den ersatta filen kan byta plats med den nya versionen. */
  kan_bytas: boolean;
}

export interface Papperskorg {
  /** Skickas med när filerna i listan ska återställas eller raderas. */
  version: number;
  poster: Korgpost[];
  /** Antalet filer från andra mappar, som inte visas. */
  andra: number;
  /** Antalet dolda Mac-filer som ligger bredvid sina filer. */
  medfoljande: number;
  meddelanden: Text[];
  platser: [string, string];
}

export interface Kopieringslage {
  verifierar: boolean;
  /** Kopierade eller verifierade byte sammanlagt. */
  byte: number;
  /** Filen som läses just nu, och byte av den. */
  fil: [nr: number, byte: number] | null;
  handelser: Kopieringshandelse[];
  vill_stanga: boolean;
}

/** Filerna anges med sin plats i det som skickades till `forberedKopiering`. */
export type Kopieringshandelse =
  | { kopierad: number }
  | { fel: string }
  | { verifierad: { nr: number; fel: Text | null } };

/** När en profil körs av sig själv. Dagarna börjar med måndag. */
export interface Schema {
  /** Tomt för ett nytt schema. */
  id: string;
  /** Får vara tomt. Då visas tiden i stället. */
  namn: string;
  /** Ett avstängt schema körs inte. */
  pa: boolean;
  dagar: boolean[];
  timme: number;
  minut: number;
  /** Startas av Windows även när Pixynk är stängt. */
  aven_stangt: boolean;
  kopiera: boolean;
  riktning: "bada_hall" | "till_malet";
  /** Visa i en notis i Windows hur körningen går. */
  notis: boolean;
}

/** Vad ett schema gjorde med två mappar. */
export interface Parkorning {
  mappar: [string, string];
  lika: number;
  kopierade: number;
  /** Så många av de kopierade ersatte en äldre version. */
  ersatta: number;
  /** Raderade på den ena sidan, och därför lagda i papperskorgen på den andra. */
  slangda: number;
  nya_mappar: number;
  borttagna_mappar: number;
  misslyckade: number;
  okopierade: number;
  /** Raderade på den ena sidan, och väntar på användaren. */
  raderade: number;
  vantar: number;
  besked: Text | null;
  /** Så många filer väntar, eftersom något var ovanligt. */
  sparrade: number;
  /** Så många av dem är raderade på den ena sidan. */
  sparrade_raderade: number;
  /** Om användaren behöver titta på det som hände. */
  titta: boolean;
  /** Kopierade men inte verifierade, och så många av dem som ersatte en äldre. */
  overifierade: number;
  overifierade_ersatta: number;
  /** Kopior från en tidigare körning som blev verifierade nu. */
  efterat: number;
  /** Ändrade sedan pausen, och därför inte kopierade. */
  andrade: number;
  rapporter: string[];
}

/** En körning som är pausad, och vad som var kvar av steget. */
export interface Paus {
  nar: string;
  steg: Schemaforlopp["steg"];
  par: number;
  antal_par: number;
  /** Det som är kvar av steget. */
  filer: number;
  byte: number;
  /** Kopior som inte är verifierade än, om pausen kom medan filer kopierades. */
  att_verifiera?: number;
  verifiera_byte?: number;
}

export interface Korning {
  /** Pekar ut rapporten. Tomt om inget hände. */
  id: string;
  borjade: string;
  /** Saknas om körningen inte blev klar. */
  klar: string | null;
  pausad: Paus | null;
  par: Parkorning[];
}

/** En sparad körning. `schema` saknas för en vanlig kopiering. */
export interface Korningspost {
  id: string;
  schema: string | null;
  profil: string;
  korning: Korning;
}

/** Rapporten över en hel körning. */
export interface Korningsrapport extends Korningspost {
  /** Om användaren stoppade körningen. */
  stoppad: boolean;
  filer: Schemafiler[];
  /** Rapporterna över kopieringen och papperskorgen, för varje par. */
  rapporter: Kopieringsrapport[][];
}

export type Rapportrad = { korning: Korningspost } | { rapport: [tid: string, slag: Slag] };

export interface Schemavy {
  schema: Schema;
  profil: string;
  /** Saknas om schemat är avstängt. */
  nasta: string | null;
  senaste: Korning | null;
  /** Om användaren har öppnat schemat sedan den senaste körningen. */
  sedd: boolean;
  kors: boolean;
}

export interface Schemalista {
  scheman: Schemavy[];
  varning: Text | null;
  /** Hur långt schemat som körs just nu har kommit. */
  forlopp: Schemaforlopp | null;
}

export interface Schemaforlopp {
  id: string;
  steg: "jamfor" | "forbereder" | "kopierar" | "verifierar" | "rensar";
  par: number;
  antal_par: number;
  /** Vad jämförelsen gör, och dess andel i tusendelar. */
  text: Text;
  andel: number | null;
  filer: number;
  alla_filer: number;
  byte: number;
  alla_byte: number;
  fil: { sokvag: string; till: Till; byte: number; storlek: number } | null;
  /** Byte per sekund, och sekunder som återstår av steget. */
  hastighet: number | null;
  kvar: number | null;
}

/** Filer från en körning som inte är kopierade. */
export interface Schemagrupp {
  slag: "ny" | "raderad" | "skiljer";
  /** Hela antalet. Bara de första filerna finns med. */
  antal: number;
  filer: { kalla: string | null; mal: string | null; vad: Text | null }[];
}

export interface Schemafiler {
  mappar: [string, string];
  grupper: Schemagrupp[];
  /** Tomma mappar som togs bort, och sidan de låg på. */
  borttagna: [Till, string][];
  /** Kopior från en tidigare körning som blev verifierade nu. */
  verifierade: string[];
}

/** Vad som är sparat från tidigare verifieringar av två mappar. */
export interface Verifierat {
  klar: string | null;
  /** När en verifiering som inte blev klar började, och antalet lästa filer. */
  paborjad: [nar: string, filer: number] | null;
}

export interface Verifieringslage {
  /** Tom medan mapparna läses in. */
  sidor: [Verifieringssida, Verifieringssida] | null;
  sekunder: number;
  samtidigt: boolean;
}

export interface Verifieringssida {
  last: number;
  att_lasa: number;
  filer: number;
  alla_filer: number;
}

export interface Verifieringssumma {
  filer: number;
  storlek: number;
  som_forut: number;
  i_molnet: number;
}

export interface Fynd {
  slag: "skadad" | "olika" | "olast";
  /** Om det gäller filen i källan respektive i målet. */
  sidor: [boolean, boolean];
  finns: [boolean, boolean];
  sokvag: string;
  vad: Text;
}

export interface Verifieringssvar {
  nar: string;
  sidor: [Verifieringssumma, Verifieringssumma];
  lika: number;
  skiljer: number;
  ensamma: number;
  antal_fynd: number;
  /** De första. `antal_fynd` är alla. */
  fynd: Fynd[];
}

function anropa<T>(kommando: string, varden?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(kommando, varden);
}

export const start = () => anropa<{ version: string; ny_profil: Profil; visa: string | null }>("start");
export const profiler = () => anropa<Profil[]>("profiler");
export const spara = (profil: Profil, ersatter: string | null) =>
  anropa<Profil[]>("spara", { profil, ersatter });
export const taBort = (namn: string) => anropa<Profil[]>("ta_bort", { namn });
export const mappstart = () => anropa<Mappstart>("mappstart");
export const visaMapp = (sokvag: string) => anropa<Visning>("visa_mapp", { sokvag });
export const valjMapp = (sokvag: string) => anropa<Mapp>("valj_mapp", { sokvag });
export const grenar = (
  mappar: Mappar,
  filter: string[],
  nyckel: string,
  a: string[],
  b: string[],
) => anropa<Grenar>("grenar", { mappar, filter, nyckel, a, b });
/** Med `platser` jämförs bara de filerna, för varje par i profilen. */
export const jamfor = (profil: Profil, platser: string[][] | null = null) =>
  anropa<Parresultat[]>("jamfor", { profil, platser });
export const lage = () => anropa<Lage | null>("lage");
export const avbryt = (pausa: boolean) => anropa<null>("avbryt", { pausa });
export const pausat = () => anropa<Pausad[]>("pausat");
/** Slutar vänta på något som är pausat. */
export const stoppaPausat = (id: string) => anropa<Pausad[]>("stoppa_pausat", { id });
/** Filerna som ser likadana ut. Deras radnummer kommer efter de andra radernas. */
export const lika = (par: number) => anropa<Lika[]>("lika", { par });
/**
 * En bildfil. Tom om det inte finns någon bild att visa. `hojd` räcker om den
 * måste avkodas. Med `versioner` gäller platsen svaret från `jamforVersioner`.
 */
export const bild = (plats: Filplats, hojd: number, versioner: boolean) =>
  anropa<ArrayBuffer>("bild", { plats, hojd, versioner });
export const bilduppgifter = (par: number, rad: number, versioner: boolean) =>
  anropa<Uppgift[]>("bilduppgifter", { par, rad, versioner });
export const beskrivSkillnad = (par: number, rad: number, versioner: boolean) =>
  anropa<Beskrivning>("beskriv_skillnad", { par, rad, versioner });
export const visaIUtforskaren = (plats: Filplats, versioner: boolean) =>
  anropa<null>("visa_i_utforskaren", { plats, versioner });
/** Sparar en rapport och ger filens sökväg. */
export const exportera = (mapp: string, format: "html" | "csv", sprak: Sprak) =>
  anropa<string>("exportera", { mapp, format, sprak });
export const kopieringsval = (mappar: Mappar) => anropa<Kopieringsval>("kopieringsval", { mappar });
export const tillatKopiering = (mappar: Mappar, pa: boolean) =>
  anropa<null>("tillat_kopiering", { mappar, pa });
export const tillatNatverk = (mappar: Mappar, sida: "kalla" | "mal", pa: boolean) =>
  anropa<null>("tillat_natverk", { mappar, sida, pa });
/** Kontrollerar och provkör det som är valt. Ändrar inget. Ger det som hindrar. */
export const forberedKopiering = (par: number, val: { rad: number; till: Till }[]) =>
  anropa<Hinder[]>("forbered_kopiering", { par, val });
/** Kopierar det som förbereddes senast. */
export const kopiera = () => anropa<Kopierat>("kopiera");
/** Jämför filerna som är kvar av en pausad kopiering, och förbereder den. */
export const fortsattKopiering = (id: string) => anropa<Fortsattning>("fortsatt_kopiering", { id });
/** Läget, med det som har hänt efter de `sedda` första händelserna. */
export const kopieringslage = (sedda: number) => anropa<Kopieringslage | null>("kopieringslage", { sedda });
export const avbrytKopiering = (pausa: boolean) => anropa<null>("avbryt_kopiering", { pausa });
/** De sparade rapporterna, den nyaste först. */
export const rapporter = () => anropa<Rapportrad[]>("rapporter");
export const lasKorning = (id: string) => anropa<Korningsrapport>("las_korning", { id });
/** Jämför den gamla versionen av en ersatt fil med den nya. Den gamla blir `a`. */
export const jamforVersioner = (tid: string, nr: number) =>
  anropa<Parresultat[]>("jamfor_versioner", { tid, nr });
/** Papperskorgen för mapparna i en rapport, om de fortfarande är tillåtna. */
export const rapportkorg = (tid: string) => anropa<Papperskorg | null>("rapportkorg", { tid });
export const lasRapport = (tid: string) => anropa<Kopieringsrapport>("las_rapport", { tid });
/** Visar filen på sin plats, eller den som ligger i papperskorgen, i Utforskaren. */
export const visaFil = (tid: string, nr: number, undanlagd: boolean) =>
  anropa<null>("visa_fil", { tid, nr, undanlagd });
export const tillatPapperskorg = (mappar: Mappar, pa: boolean) =>
  anropa<null>("tillat_papperskorg", { mappar, pa });
/** Väljer mappen som papperskorgen ska ligga i. `null` är den vanliga platsen. */
export const valjKorgplats = (mappar: Mappar, sida: "kalla" | "mal", plats: string | null) =>
  anropa<null>("valj_korgplats", { mappar, sida, plats });
/** Ångrar filerna med de här numren i en rapport. */
export const angraKopiering = (tid: string, nr: number[]) => anropa<Kopieringssvar>("angra_kopiering", { tid, nr });
/** `till` i varje val är sidan som filen ligger på. */
export const flyttaTillPapperskorgen = (par: number, val: { rad: number; till: Till }[]) =>
  anropa<Kopieringssvar>("flytta_till_papperskorgen", { par, val });
export const papperskorg = (mappar: Mappar) => anropa<Papperskorg>("papperskorg", { mappar });
export const aterstall = (version: number, nr: number[]) => anropa<Kopieringssvar>("aterstall", { version, nr });
/** Lägger tillbaka ersatta filer. De nya versionerna hamnar i papperskorgen. */
export const bytTillbaka = (version: number, nr: number[]) => anropa<Kopieringssvar>("byt_tillbaka", { version, nr });
/** Raderar för gott. Användaren måste ha svarat ja på en egen fråga först. */
export const radera = (version: number, nr: number[]) => anropa<Kopieringssvar>("radera", { version, nr });
export const visaKorgfil = (version: number, nr: number) => anropa<null>("visa_korgfil", { version, nr });
export const visaKorgmapp = (version: number, sida: Till) => anropa<null>("visa_korgmapp", { version, sida });
/** Vad som är sparat från tidigare verifieringar av ett par i profilen. */
export const verifierat = (profil: Profil, par: number) => anropa<Verifierat>("verifierat", { profil, par });
/** Läser alla filer i ett par. `null` om användaren avbröt. */
export const verifiera = (profil: Profil, par: number, borjaOm: boolean) =>
  anropa<Verifieringssvar | null>("verifiera", { profil, par, borjaOm });
export const verifieringslage = () => anropa<Verifieringslage | null>("verifieringslage");
export const avbrytVerifiering = () => anropa<null>("avbryt_verifiering");
/** Filen är som den ska. Nästa verifiering utgår från det den innehåller nu. */
export const godkannFynd = (nr: number) => anropa<null>("godkann_fynd", { nr });
export const visaFynd = (nr: number, b: boolean) => anropa<null>("visa_fynd", { nr, b });
/** Med `kontrollera` frågas Windows om tiderna finns kvar. */
export const scheman = (kontrollera: boolean) => anropa<Schemalista>("scheman", { kontrollera });
/** Sparar ett schema. Svarar med dess id och alla scheman. */
export const sparaSchema = (profil: string, schema: Schema) =>
  anropa<[id: string, lista: Schemalista]>("spara_schema", { profil, schema });
export const pausaSchema = (id: string, pa: boolean) => anropa<Schemalista>("pausa_schema", { id, pa });
export const raderaSchema = (id: string) => anropa<Schemalista>("radera_schema", { id });
/**
 * Svaret när körningen har stoppats av något ovanligt: kopiera allt, eller lägg
 * det som är raderat på den ena sidan i papperskorgen på den andra.
 */
export type Anda = "nej" | "kopiera" | "rensa";
/** Kör schemat nu. Svarar när det är klart. */
export const korSchema = (id: string, anda: Anda) => anropa<null>("kor_schema", { id, anda });
/** Språket för det som visas utanför fönstret. */
export const valjSprak = (sprak: Sprak) => anropa<null>("valj_sprak", { sprak });
/** Stoppar eller pausar körningen. En körning som redan är pausad avslutas. */
export const stoppaSchema = (id: string, pausa: boolean) => anropa<null>("stoppa_schema", { id, pausa });
/** Filerna från schemats senaste körning som inte är kopierade. */
export const schematsFiler = (id: string) => anropa<Schemafiler[]>("schemats_filer", { id });
export const schemaSett = (id: string) => anropa<null>("schema_sett", { id });
