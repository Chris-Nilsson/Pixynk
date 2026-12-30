// Provar Verifiera, tomma mappar och schemat som en användare. Körs inuti
// sidan av prova_schema.ps1. `steg` är "borja", "mitten",
// "pausa" eller "sluta".
async (steg, mappar) => {
  const vanta = async (vad, villkor) => {
    for (let i = 0; i < 300; i++) {
      const svar = villkor();
      if (svar) return svar;
      await new Promise((klar) => setTimeout(klar, 100));
    }
    throw new Error(`Hände inte: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const alla = (vad, i = document) => [...i.querySelectorAll(vad)];
  const knapp = (text, i = document) =>
    vanta(`knappen ${text}`, () => alla("button", i).find((k) => k.textContent === text && !k.disabled && k.offsetParent));
  const klicka = async (text, i) => (await knapp(text, i)).click();
  const kontrollera = (vad, sant) => {
    if (!sant) throw new Error(`Fel: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const resultat = document.getElementById("resultatvy");
  const vy = document.getElementById("kopieringsvy");
  const filter = (text) => alla(".filter button", resultat).find((k) => k.textContent.startsWith(text));
  const status = () => document.getElementById("schemastatus")?.innerText ?? "";
  const verifiera = async () => {
    await klicka("Verifiera");
    await klicka("Starta", vy);
    await vanta("att verifieringen är klar", () => vy.dataset.steg === "verifierat");
    return vy.innerText;
  };

  const utfalld = async () => {
    for (const mapp of alla("details", vy)) mapp.open = true;
    // Det som fälls ut byggs strax efteråt, och papperskorgen läses.
    await new Promise((klar) => setTimeout(klar, 500));
    return vy.innerText;
  };

  await vanta("start", () => document.body.dataset.klar);
  const sprak = document.getElementById("sprak");
  sprak.value = "sv";
  sprak.dispatchEvent(new Event("change"));
  const profil = document.getElementById("profiler");

  if (steg === "borja") {
    profil.value = "";
    profil.dispatchEvent(new Event("change"));
    for (const [nummer, sokvag] of [mappar.kalla, mappar.mal].entries()) {
      alla("[data-sida]")[nummer].click();
      const ruta = await vanta("mapprutan", () => document.querySelector("dialog.mappval"));
      await vanta("mapplistan", () => ruta.querySelector("input").value && !ruta.querySelector("[aria-busy=true]"));
      ruta.querySelector("input").value = sokvag;
      await klicka("Välj den här mappen", ruta);
      await vanta(`${sokvag} vald`, () => !ruta.isConnected);
    }
    const namn = document.getElementById("namn");
    namn.value = "Schemaprov";
    namn.dispatchEvent(new Event("input"));
    await klicka("Spara profil");
    await vanta("att profilen är sparad", () => profil.value === "pSchemaprov");

    const forsta = await verifiera();
    kontrollera("inga skadade filer första gången", forsta.includes("Inga skadade filer hittades"));
    await klicka("Till mapparna", vy);

    // Schemat får kopiera och använda papperskorgen.
    const tillat = (nr) => alla(".tillat input")[nr];
    for (const nr of [0, 1]) {
      await vanta("rutan", () => tillat(nr) && !tillat(nr).disabled);
      tillat(nr).click();
      await vanta("att det är tillåtet", () => tillat(nr)?.checked && !tillat(nr).disabled);
    }
    // En bild i två olika mappar är två skillnader, och en tom mapp syns.
    await klicka("Jämför");
    await vanta("resultatet", () => !resultat.hidden);
    const oversikt = resultat.innerText;
    kontrollera("bilderna", filter("Bara i Källa")?.textContent.includes("2") && filter("Bara i Mål")?.textContent.includes("1"));
    kontrollera("inget om flyttade filer", !oversikt.toLowerCase().includes("flytta"));
    kontrollera("den tomma mappen", oversikt.includes("Tomma mappar: 1 bara i Källa"));
    filter("Tomma mappar").click();
    await vanta("mappen", () => resultat.querySelector(".mapprad"));
    for (const mapp of alla(".mapprad[aria-expanded=false]", resultat)) mapp.click();
    (await vanta("raden", () => resultat.querySelector(".filrad"))).click();
    await vanta("uppgifterna om mappen", () => resultat.querySelector(".detalj").innerText.includes("Kopieras den skapas en likadan mapp"));
    await klicka("Till mapparna", resultat);

    const ruta = document.getElementById("scheman");
    await vanta("rutan med scheman", () => ruta.innerText.includes("Inga scheman än"));
    await klicka("Nytt schema", ruta);
    await vanta("sidan för schemat", () => vy.querySelector(".schemaval"));
    const val = () => alla(".schemaval :is([type=checkbox], [type=radio])", vy);
    // Sju dagar, även när Pixynk är stängt, Källa till Mål, och en notis.
    const metod = (vilken) => vy.querySelector(`.schemaval [value=${vilken}]`);
    kontrollera("standardvalen", val().filter((i) => i.checked).length === 10 && val()[7].checked && metod("till_malet").checked);
    metod("bada_hall").click();
    await vanta("texten om båda håll", () => vy.innerText.includes("Raderar du en fil på ena sidan tas den bort på den andra också"));
    kontrollera("profilen", document.getElementById("schemaprofil").value === "Schemaprov");
    document.getElementById("schemanamn").value = "Varje kväll";
    document.getElementById("schemanamn").dispatchEvent(new Event("input", { bubbles: true }));
    await klicka("Spara schemat", vy);
    await vanta("bekräftelsen", () => vy.innerText.includes("Schemat är sparat och påslaget"));
    kontrollera("nästa körning", status().includes("Nästa körning"));
    kontrollera("uppgiften finns i Windows", !vy.innerText.includes("saknas i Windows"));

    // Ett till för samma profil, på en annan tid. Det stängs av i listan.
    await klicka("Duplicera", vy);
    await vanta("kopian", () => vy.querySelector("h1").textContent === "Nytt schema");
    const timme = vy.querySelector(".dagar select");
    timme.value = "6";
    timme.dispatchEvent(new Event("change", { bubbles: true }));
    const minut = alla(".dagar select", vy)[1];
    minut.value = "7";
    minut.dispatchEvent(new Event("change", { bubbles: true }));
    await klicka("Spara schemat", vy);
    await vanta("bekräftelsen för kopian", () => vy.innerText.includes("Schemat är sparat och påslaget"));
    await klicka("Klar", vy);
    await vanta("två aktiva", () => ruta.offsetParent && ruta.innerText.includes("2 aktiva"));
    await klicka("Alla scheman", ruta);
    const rad = (text) => alla(".schematabell .schemarad", vy).find((r) => r.innerText.includes(text));
    (await vanta("kopian i listan", () => rad("Alla dagar 06:07"))).querySelector(".reglage").click();
    await vanta("att kopian är avstängd", () => rad("Alla dagar 06:07")?.innerText.includes("Avstängt"));
    const lista = vy.innerText;
    kontrollera("märkningen", lista.includes("Källa ⇄ Mål"));
    return `${forsta}\n${oversikt}\n${lista}`;
  }

  const ruta = document.getElementById("scheman");
  if (steg === "mitten") {
    // Schemat har körts medan fönstret var stängt.
    await vanta("beskedet om schemat", () => ruta.innerText.includes("5 filer kopierades och verifierades. 1 tom mapp skapades"));
    const besked = ruta.innerText;
    kontrollera("beskedet", besked.includes("Varje kväll") && besked.includes("1 aktivt, 1 avstängt"));
    await klicka("Öppna", ruta);
    await vanta("den senaste körningen", () => status().includes("5 filer kopierades"));
    const korning = status();
    await klicka("Visa rapporten", vy);
    await vanta("rapporten", () => vy.dataset.steg === "rapport" && vy.innerText.includes("Körningen är klar"));
    const rapport = await utfalld();
    kontrollera("båda sidorna", rapport.includes("ny å.txt") && rapport.includes("ny i målet.jpg") && rapport.includes("Höst"));
    return `${besked}\n${korning}\n${rapport}`;
  }

  if (steg === "pausa") {
    // En stor fil pausas mitt i, och blir klar när användaren vill.
    await klicka("Öppna", ruta);
    await klicka("Kör nu", vy);
    await vanta("att filen kopieras", () => status().includes("stor.bin"));
    await klicka("Pausa körningen", vy);
    // På en snabb dator kan filen redan vara kopierad, eller till och med
    // verifierad, när pausen slår till. Texterna ska stämma med varandra.
    const lagen = [
      ["1 fil (1 GB) kvar att kopiera", "1 finns bara på en sida"],
      ["1 fil (1 GB) kvar att verifiera", "1 fil kopierades men är inte verifierade"],
      ["Pausad när allt var verifierat", "1 fil kopierades och verifierades"],
    ];
    await vanta("pausen", () => status().includes("Körningen är pausad") && status().includes("Den fortsätter först när du väljer det"));
    const pausat = status();
    const lage = lagen.findIndex(([kvar]) => pausat.replace(/\(.*? [GM]B\)/g, "(1 GB)").includes(kvar));
    kontrollera("var pausen slog till", lage >= 0);
    kontrollera("filen räknas en gång", lagen.every(([, antal], nr) => pausat.includes(antal) === (nr === lage)));
    await klicka("Klar", vy);
    await vanta("pausen på startsidan", () => ruta.offsetParent && ruta.innerText.includes("1 pausad"));
    await klicka("Öppna", ruta);
    await klicka("Fortsätt", vy);
    await vanta("att körningen är klar", () => status().includes("1 fil kopierades och verifierades") && !status().includes("Körningen är pausad"));
    await klicka("Visa rapporten", vy);
    await vanta("rapporten", () => vy.dataset.steg === "rapport" && vy.innerText.includes("Körningen är klar"));
    const rapport = await utfalld();
    kontrollera("filen", rapport.includes("stor.bin"));
    return `${pausat}\n${rapport}`;
  }

  // En fil raderades på ena sidan, en ändrades på ena och en på båda.
  await vanta("beskedet om körningen", () => ruta.innerText.includes("1 fil skiljer och väntar på dig"));
  await klicka("Öppna", ruta);
  await vanta("körningen", () => status().includes("1 fil lades i papperskorgen, eftersom den är raderad på andra sidan"));
  const korning = status();
  kontrollera("den ändrade filen", korning.includes("1 fil kopierades och verifierades, 1 av dem ersatte en äldre"));
  kontrollera("den tomma mappen", korning.includes("1 tom mapp togs bort"));
  await klicka("Visa rapporten", vy);
  await vanta("rapporten", () => vy.dataset.steg === "rapport" && vy.innerText.includes("Körningen är klar, men allt är inte lika"));
  const rapport = await utfalld();
  const filrad = (namn) => alla("li", vy).find((rad) => !rad.querySelector("li") && rad.innerText.includes(namn));
  kontrollera("den raderade filen", rapport.includes("Lagt i papperskorgen: 1 fil") && filrad("ny i målet.jpg"));
  await knapp("Återställ", filrad("ny i målet.jpg"));
  await knapp("Jämför versionerna", filrad("ny å.txt"));
  kontrollera("det andra i rapporten", rapport.includes("1 tom mapp borttagen") && rapport.includes("krock.txt"));
  await klicka("Till schemat", vy);
  await klicka("Visa filerna", vy);
  await vanta("filerna som väntar", () => vy.innerText.includes("Skiljer mellan Källa och Mål: 1"));
  const vantar = vy.innerText;
  kontrollera("filen som väntar", vantar.includes("krock.txt") && vantar.includes("Ändrad på båda sidor"));
  await klicka("krock.txt", vy);
  await vanta("filen sida vid sida", () => !resultat.hidden && resultat.querySelector(".detalj")?.innerText.includes("krock.txt"));
  kontrollera("bara filen som väntar", !resultat.innerText.includes("lika.jpg"));
  await klicka("Till filerna som väntar", resultat);
  await vanta("filerna igen", () => vy.offsetParent && vy.innerText.includes("Skiljer mellan Källa och Mål: 1"));
  await klicka("Till schemat", vy);
  await klicka("Stäng av schemat", vy);
  await vanta("att schemat är avstängt", () => status().includes("Schemat är avstängt"));
  await klicka("Klar", vy);
  await vanta("startsidan", () => ruta.offsetParent && ruta.innerText.includes("2 avstängda"));

  // En fil i målet är skadad, med samma storlek och tid.
  profil.value = "pSchemaprov";
  profil.dispatchEvent(new Event("change"));
  await vanta("profilen", () => document.getElementById("namn").value === "Schemaprov");
  const skadad = await verifiera();
  kontrollera("den skadade filen", skadad.includes("Kan vara skadad: 1 fil") && skadad.includes("lika.jpg"));
  kontrollera("bara målet är skadat", vy.querySelector(".fynd .sidmarke.mal") && !vy.querySelector(".fynd .sidmarke.kalla"));
  await klicka("Jämför", vy);
  await vanta("resultatet", () => !resultat.hidden);
  // Den skadade filen, och den som ändrades på båda sidor.
  kontrollera("två filer skiljer i jämförelsen", filter("Innehållet skiljer")?.textContent.includes("2"));
  filter("Innehållet skiljer").click();
  for (const mapp of alla(".mapprad[aria-expanded=false]", resultat)) mapp.click();
  kontrollera("den skadade syns i jämförelsen", alla(".filrad", resultat).some((rad) => rad.innerText.includes("lika.jpg")));
  return `${korning}\n${rapport}\n${vantar}\n${skadad}`;
};
