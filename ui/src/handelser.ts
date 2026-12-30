// Vad som hände i en körning, i ord och siffror. Samma på startsidan, på
// schemats sida och i rapporten.

import { filer } from "./andring.js";
import type { Korning, Parkorning, Paus, Pausad } from "./api.js";
import { storlek } from "./resultat.js";
import { antal, lokal, t, tal } from "./sprak.js";

type Falt = { [K in keyof Parkorning]: Parkorning[K] extends number ? K : never }[keyof Parkorning];

/** Räknar ihop paren. Uppgifter som inte fanns i en äldre version är noll. */
export const summa = (par: Parkorning[], falt: Falt): number => par.reduce((hittills, p) => hittills + (p[falt] ?? 0), 0);

const tommaMappar = (n: number) => antal(n, t("tom mapp", "empty folder"), t("tomma mappar", "empty folders"));

/** Det som hände, och det som väntar, i korta delar. */
export function handelser(par: Parkorning[], medLika = false): string[] {
  const del = (falt: Falt, text: (n: number) => string): string[] => {
    const n = summa(par, falt);
    return n > 0 ? [text(n)] : [];
  };
  const ersatta = summa(par, "ersatta");
  const lika = tal(summa(par, "lika"));
  return [
    ...(medLika ? [t(`${lika} ser likadana ut`, `${lika} look the same`)] : []),
    ...del("kopierade", (n) =>
      ersatta > 0
        ? t(`${filer(n)} kopierades och verifierades, ${tal(ersatta)} av dem ersatte en äldre`, `${filer(n)} copied and verified, ${tal(ersatta)} of them replaced an older one`)
        : t(`${filer(n)} kopierades och verifierades`, `${filer(n)} copied and verified`),
    ),
    ...del("efterat", (n) =>
      t(
        `${n === 1 ? "1 kopia" : `${tal(n)} kopior`} från en tidigare körning verifierades`,
        `${antal(n, "copy", "copies")} from an earlier run verified`,
      ),
    ),
    ...del("nya_mappar", (n) => t(`${tommaMappar(n)} skapades`, `${tommaMappar(n)} created`)),
    ...del("slangda", (n) =>
      t(`${filer(n)} lades i papperskorgen, eftersom ${n === 1 ? "den är raderad" : "de är raderade"} på andra sidan`, `${filer(n)} moved to the recycle bin, because deleted on the other side`),
    ),
    ...del("borttagna_mappar", (n) => t(`${tommaMappar(n)} togs bort`, `${tommaMappar(n)} removed`)),
    ...del("overifierade", (n) => t(`${filer(n)} kopierades men är inte verifierade`, `${filer(n)} copied but not verified`)),
    ...del("misslyckade", (n) => t(`${filer(n)} gick inte att föra över`, `${filer(n)} could not be transferred`)),
    ...del("andrade", (n) => t(`${filer(n)} ändrades eller togs bort under pausen och kopierades inte`, `${filer(n)} changed or removed during the pause and not copied`)),
    ...del("vantar", (n) => t(`${filer(n)} skiljer och väntar på dig`, `${filer(n)} differ and are waiting for you`)),
    ...del("raderade", (n) =>
      t(`${filer(n)} är ${n === 1 ? "raderad" : "raderade"} på ena sidan och väntar på dig`, `${filer(n)} deleted on one side and waiting for you`),
    ),
  ];
}

/** Hur mycket som är kvar av det som är pausat: "120 filer (3,2 GB) kvar att kopiera". */
export function kvarAv({ steg, filer: n, byte, par, antal_par, att_verifiera, verifiera_byte }: Pick<Paus, "steg" | "filer" | "byte"> & Partial<Paus>): string {
  // Pausen kan slå till precis när allt är läst.
  const last = steg === "verifierar" && n === 0;
  const mangd = (n: number, byte: number) => (byte > 0 ? `${filer(n)} (${storlek(byte)})` : filer(n));
  const sedan = att_verifiera
    ? t(
        ` och ${mangd(att_verifiera, verifiera_byte ?? 0)} kvar att verifiera`,
        ` and ${mangd(att_verifiera, verifiera_byte ?? 0)} left to verify`,
      )
    : "";
  const text = {
    jamfor: t("Pausad medan mapparna jämfördes", "Paused while comparing the folders"),
    forbereder: t("Pausad innan kopieringen började", "Paused before the copying started"),
    kopierar: t(`${mangd(n, byte)} kvar att kopiera`, `${mangd(n, byte)} left to copy`) + sedan,
    verifierar: last
      ? t("Pausad när allt var verifierat", "Paused when everything was verified")
      : t(`${mangd(n, byte)} kvar att verifiera`, `${mangd(n, byte)} left to verify`),
    rensar: t(`${mangd(n, byte)} kvar att flytta till papperskorgen`, `${mangd(n, byte)} left to move to the recycle bin`),
  }[steg];
  return antal_par && antal_par > 1 && par ? t(`${text}, mappar ${par} av ${antal_par}`, `${text}, folders ${par} of ${antal_par}`) : text;
}

/** Det som är kvar av en pausad vanlig kopiering. */
export function kvarAvKopiering({ filer: n, byte, overifierade, verifiera_byte }: NonNullable<Pausad["kopiering"]>): string {
  const v = overifierade?.length ?? 0;
  return n > 0
    ? kvarAv({ steg: "kopierar", filer: n, byte, att_verifiera: v, verifiera_byte: verifiera_byte ?? 0 })
    : kvarAv({ steg: "verifierar", filer: v, byte: verifiera_byte ?? 0 });
}

/** Vad som hände, i en rad. */
export function sammanfattning(korning: Korning, medKvar = true): string {
  const delar = handelser(korning.par);
  if (korning.pausad) return [...(medKvar ? [kvarAv(korning.pausad)] : []), ...delar].join(". ");
  if (!korning.klar) return t("Körningen blev inte klar", "The run did not finish");
  const gjort = (["kopierade", "slangda", "nya_mappar", "borttagna_mappar", "overifierade", "efterat"] as const).some(
    (falt) => summa(korning.par, falt) > 0,
  );
  if (gjort) return delar.join(". ");
  const stoppad = korning.par.some((par) => par.titta && par.besked);
  return [stoppad ? t("Stoppades, inget kopierades", "Stopped, nothing was copied") : t("Inget kopierades", "Nothing was copied"), ...delar].join(". ");
}

/** Gör "2026-12-29 20:00" till "i morgon 20:00". */
export function nar(tid: string): string {
  const [dag = "", klocka = ""] = tid.split(" ");
  const nu = new Date();
  // Klockan 12 hamnar aldrig på fel dygn när sommartiden börjar eller slutar.
  const da = new Date(`${dag}T12:00:00`);
  const dygn = Math.round((da.getTime() - new Date(nu.getFullYear(), nu.getMonth(), nu.getDate(), 12).getTime()) / 86_400_000);
  const nara: Record<number, string> = {
    [-1]: t("i går", "yesterday"),
    0: t("i dag", "today"),
    1: t("i morgon", "tomorrow"),
  };
  const ord = nara[dygn] ?? (dygn > 1 && dygn < 7 ? da.toLocaleDateString(lokal(), { weekday: "long" }) : dag);
  return `${ord} ${klocka}`;
}
