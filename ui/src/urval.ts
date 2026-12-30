// Samma regler som i kärnan (urval.rs): närmaste mapp med en regel avgör.

export type Regler = Record<string, boolean>;

function ovanfor(nyckel: string): string {
  const slut = nyckel.lastIndexOf("\\");
  return slut < 0 ? "" : nyckel.slice(0, slut);
}

export function arVald(regler: Regler, nyckel: string): boolean {
  for (let del = nyckel; ; del = ovanfor(del)) {
    const regel = regler[del];
    if (regel !== undefined) return regel;
    if (del === "") return true;
  }
}

function inuti(nyckel: string, mapp: string): boolean {
  return nyckel !== mapp && (mapp === "" || nyckel.startsWith(`${mapp}\\`));
}

/** Om någon undermapp har ett annat val än mappen själv. */
export function arBlandad(regler: Regler, nyckel: string): boolean {
  const vald = arVald(regler, nyckel);
  return Object.entries(regler).some(([regel, v]) => v !== vald && inuti(regel, nyckel));
}

/** Kryssar mappen och allt i den i eller ur. */
export function kryssa(regler: Regler, nyckel: string, vald: boolean): void {
  for (const regel of Object.keys(regler)) {
    if (regel === nyckel || inuti(regel, nyckel)) delete regler[regel];
  }
  if (arVald(regler, nyckel) !== vald) regler[nyckel] = vald;
}
