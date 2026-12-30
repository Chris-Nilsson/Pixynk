// Små hjälpare för att bygga sidan. Text sätts alltid som text, aldrig som HTML.

import { t } from "./sprak.js";

type Barn = Node | string;

export function el<K extends keyof HTMLElementTagNameMap>(
  tagg: K,
  egenskaper: Partial<HTMLElementTagNameMap[K]> = {},
  ...barn: Barn[]
): HTMLElementTagNameMap[K] {
  const element = Object.assign(document.createElement(tagg), egenskaper);
  element.append(...barn);
  return element;
}

export function knapp(text: string, vidKlick: () => void, klass = ""): HTMLButtonElement {
  const element = el("button", { type: "button", className: klass }, text);
  element.addEventListener("click", vidKlick);
  return element;
}

export function hamta<T extends HTMLElement>(id: string, typ: new () => T): T {
  const element = document.getElementById(id);
  if (!(element instanceof typ)) throw new Error(`#${id} saknas`);
  return element;
}

/** Ställer en fråga i en ruta. Esc och den vänstra knappen svarar nej. */
export function fraga(text: string, ja: string, nej: string, klass = "viktig"): Promise<boolean> {
  return new Promise((svara) => {
    const ruta = el("dialog", { className: "fraga" });
    ruta.append(
      ...text.split("\n").map((stycke) => el("p", {}, stycke)),
      el(
        "div",
        { className: "knappar" },
        knapp(nej, () => ruta.close()),
        knapp(ja, () => ruta.close("ja"), klass),
      ),
    );
    ruta.addEventListener("close", () => {
      ruta.remove();
      svara(ruta.returnValue === "ja");
    });
    document.body.append(ruta);
    ruta.showModal();
  });
}

/** Låter användaren välja ett av flera alternativ, eller null om rutan stängs. */
export function alternativ<T extends string>(
  text: string,
  val: [text: string, varde: T][],
  /** Ett alternativ per rad, för långa texter. */
  rader = false,
): Promise<T | null> {
  return new Promise((svara) => {
    let valt: T | null = null;
    const ruta = el("dialog", { className: "fraga" });
    const knappar = val.map(([namn, varde]) =>
      knapp(namn, () => {
        valt = varde;
        ruta.close();
      }),
    );
    const avbryt = knapp(t("Avbryt", "Cancel"), () => ruta.close());
    ruta.append(
      el("p", {}, text),
      rader
        ? el("div", { className: "knappar rader" }, ...knappar, avbryt)
        : el("div", { className: "knappar" }, avbryt, ...knappar),
    );
    ruta.addEventListener("close", () => {
      ruta.remove();
      svara(valt);
    });
    document.body.append(ruta);
    ruta.showModal();
  });
}
