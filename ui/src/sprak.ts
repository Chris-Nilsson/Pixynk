// Svenska och engelska. Varje text står på båda språken där den används.

export type Sprak = "sv" | "en";

/** Text på båda språken. */
export interface Text {
  sv: string;
  en: string;
}

let valt: Sprak = "sv";

export function sprak(): Sprak {
  return valt;
}

export function t(sv: string, en: string): string {
  return valt === "sv" ? sv : en;
}

/** En text som kommer från Rust. */
export function tt(text: Text): string {
  return text[valt];
}

/** Fel från Rust har båda språken. Andra fel visas som de är. */
export function feltext(fel: unknown): string {
  return typeof fel === "object" && fel !== null && "sv" in fel ? tt(fel as Text) : String(fel);
}

export function lokal(): string {
  return valt === "sv" ? "sv-SE" : "en-GB";
}

export function tal(n: number): string {
  return n.toLocaleString(lokal());
}

export function antal(n: number, en: string, flera: string): string {
  return `${tal(n)} ${n === 1 ? en : flera}`;
}

/** Språket från förra gången, annars datorns. */
export function sparatSprak(): Sprak {
  const sparat = localStorage.getItem("sprak");
  if (sparat === "sv" || sparat === "en") return sparat;
  return navigator.language.startsWith("sv") ? "sv" : "en";
}

/**
 * Byter språk på det som står i index.html. Där står svenskan i sidan och
 * engelskan i data-en. Med data-falt gäller den ett fält i stället för texten.
 */
export function bytSprak(nytt: Sprak): void {
  valt = nytt;
  document.documentElement.lang = nytt;
  for (const element of document.querySelectorAll<HTMLElement>("[data-en]")) {
    const falt = element.dataset["falt"];
    const nu = falt ? element.getAttribute(falt) : element.textContent;
    const svenska = (element.dataset["sv"] ??= nu ?? "");
    const text = t(svenska, element.dataset["en"] ?? "");
    if (falt) element.setAttribute(falt, text);
    else element.textContent = text;
  }
}
