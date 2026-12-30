// Visar bilder ur resultatet. De ritas på en canvas och sparas aldrig.

import { bild, type Filplats, type Version } from "./api.js";
import { el } from "./dom.js";
import { feltext, t } from "./sprak.js";

/** Så höga bilder begärs till den valda filen. */
const STOR = 1000;

/** HEIC och nyare mobilfilmer går bara att avkoda med ett tillägg till Windows. */
const KRAVER_TILLAGG = /\.(heic|heif|hif|mov|mp4|m4v|mkv)$/i;
const tillagg = () =>
  t(
    "Windows kan behöva tillägget HEIF eller HEVC från Microsoft Store.",
    "Windows may need the HEIF or HEVC extension from Microsoft Store.",
  );

interface Jobb {
  duk: HTMLCanvasElement;
  plats: Filplats;
  hojd: number;
  klar: (text: string) => void;
  /** Om platsen gäller versionerna i en rapport, och inte resultatet. */
  versioner: boolean;
}

/** Så många filer läses samtidigt, så att en långsam nätverksdisk hinner med. */
const SAMTIDIGA = 2;
const MAX_SPARADE = 500;

const ko: Jobb[] = [];
let pagar = 0;
let omgang = 0;
/** Små bilder som redan är lästa. Den som använts senast ligger sist. */
const sparade = new Map<string, ImageBitmap | null>();

function nyckel(jobb: Jobb): string {
  return `${jobb.versioner}/${jobb.plats.par}/${jobb.plats.rad}/${jobb.plats.b}/${jobb.hojd}`;
}

function rita(jobb: Jobb, bitmap: ImageBitmap | null): void {
  if (bitmap) {
    jobb.duk.width = bitmap.width;
    jobb.duk.height = bitmap.height;
    jobb.duk.getContext("2d")?.drawImage(bitmap, 0, 0);
  }
  jobb.duk.dataset["bild"] = bitmap ? "ja" : "nej";
  jobb.klar(bitmap ? "" : t("Det går inte att visa någon bild ur filen.", "No picture can be shown from the file."));
}

function spara(namn: string, bitmap: ImageBitmap | null): void {
  sparade.delete(namn);
  sparade.set(namn, bitmap);
  for (const [aldst, gammal] of sparade) {
    if (sparade.size <= MAX_SPARADE) break;
    gammal?.close();
    sparade.delete(aldst);
  }
}

async function las(jobb: Jobb): Promise<void> {
  const denna = omgang;
  try {
    const data = await bild(jobb.plats, jobb.hojd, jobb.versioner);
    let bitmap: ImageBitmap | null = null;
    if (data.byteLength > 0) {
      const matt = { resizeHeight: jobb.hojd, resizeQuality: "medium" } as const;
      bitmap = await createImageBitmap(new Blob([data]), matt).catch(() => null);
    }
    if (denna !== omgang) return;
    rita(jobb, bitmap);
    // Bara de små bilderna i listan sparas. De stora tar för mycket minne.
    if (jobb.hojd < 200) spara(nyckel(jobb), bitmap);
    else bitmap?.close();
  } catch (fel) {
    if (denna === omgang) {
      jobb.klar(t("Bilden kunde inte läsas: ", "The picture could not be read: ") + feltext(fel));
    };
  }
}

function nasta(): void {
  while (pagar < SAMTIDIGA) {
    // Det som efterfrågats sist syns nu. Rader som rullat bort hoppas över.
    const jobb = ko.pop();
    if (!jobb) return;
    if (!jobb.duk.isConnected) continue;
    pagar++;
    void las(jobb).finally(() => {
      pagar--;
      nasta();
    });
  }
}

/** Fyller duken när bilden är läst. `klar` får en förklaring om det inte gick. */
export function visaBild(
  duk: HTMLCanvasElement,
  plats: Filplats,
  hojd: number,
  klar: (text: string) => void = () => {},
  versioner = false,
): void {
  const jobb = { duk, plats, hojd, klar, versioner };
  const sparad = sparade.get(nyckel(jobb));
  if (sparad !== undefined) {
    spara(nyckel(jobb), sparad);
    rita(jobb, sparad);
    return;
  }
  ko.push(jobb);
  // Vänta tills duken har satts in på sidan.
  queueMicrotask(nasta);
}

/** Den stora bilden av en fil, och vad som hände om den inte går att visa. */
export function storBild(
  { sokvag }: Version,
  plats: Filplats,
  versioner: boolean,
  marke: HTMLElement[],
  visad: (duk: HTMLCanvasElement) => void,
): HTMLElement[] {
  const duk = el("canvas", { width: 1, height: 1 });
  const text = el("p", { className: "tyst" }, t("Läser bilden", "Reading the picture"));
  const klar = (fel: string) => {
    text.textContent = fel && KRAVER_TILLAGG.test(sokvag) ? `${fel} ${tillagg()}` : fel;
    visad(duk);
  };
  visaBild(duk, plats, STOR, klar, versioner);
  return [el("div", { className: "bildruta" }, duk, ...marke), text];
}

/** Radnumren gäller bara ett resultat. Anropas när det byts. */
export function glomBilder(): void {
  omgang++;
  ko.length = 0;
  for (const bitmap of sparade.values()) bitmap?.close();
  sparade.clear();
}
