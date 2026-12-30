// Klickar i fönstret som en användare. Körs inuti sidan av prova_fonstret.ps1.
// `steg` är "spara" eller "oppna", och `mappar` är sökvägar till testmappar.
async (steg, mappar) => {
  const vanta = async (vad, villkor) => {
    for (let i = 0; i < 100; i++) {
      const svar = villkor();
      if (svar) return svar;
      await new Promise((klar) => setTimeout(klar, 100));
    }
    throw new Error(`Hände inte: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const alla = (vad, i = document) => [...i.querySelectorAll(vad)];
  const knapp = (text, i = document) =>
    vanta(`knappen ${text}`, () =>
      alla("button", i).find((k) => k.textContent === text && !k.disabled),
    );
  const klicka = async (text, i) => (await knapp(text, i)).click();
  const kontrollera = (vad, sant) => {
    if (!sant) throw new Error(`Fel: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const skriv = (id, text) => {
    const falt = document.getElementById(id);
    falt.value = text;
    falt.dispatchEvent(new Event("input"));
    falt.dispatchEvent(new Event("change"));
  };
  const oppnaVal = async (nummer) => {
    alla("[data-sida]")[nummer].click();
    return vanta("mapprutan", () => document.querySelector("dialog.mappval"));
  };
  const valj = async (nummer, sokvag) => {
    const ruta = await oppnaVal(nummer);
    ruta.querySelector("input").value = sokvag;
    await klicka("Välj den här mappen", ruta);
    await vanta(`${sokvag} vald`, () => !ruta.isConnected);
  };

  await vanta("start", () => document.body.dataset.klar);

  const bytSprak = (sprak) => {
    const falt = document.getElementById("sprak");
    falt.value = sprak;
    falt.dispatchEvent(new Event("change"));
  };

  if (steg === "spara") {
    bytSprak("sv");
    // Appens egen mapp får aldrig väljas.
    const ruta = await oppnaVal(0);
    await vanta("mapparna på systemdisken", () => alla("li button", ruta).length > 0);
    kontrollera("rutan börjar på systemdisken", ruta.querySelector("input").value === "C:\\");
    kontrollera("genväg till disken", alla(".genvagar button", ruta).some((k) => k.textContent.includes("(C:)")));
    ruta.querySelector("input").value = mappar.forbjuden;
    await klicka("Välj den här mappen", ruta);
    await vanta("spärren", () => ruta.innerText.includes("kan inte väljas"));
    await klicka("Avbryt", ruta);
    await vanta("stängd ruta", () => !ruta.isConnected);

    // Bläddra till den första mappen i stället för att skriva den.
    const lista = await oppnaVal(0);
    lista.querySelector("input").value = mappar.ovanfor;
    await klicka("Öppna", lista);
    await klicka("A1", lista);
    await vanta("A1 öppnad", () => lista.querySelector("input").value === mappar.a1);
    await klicka("Välj den här mappen", lista);
    await vanta("A1 vald", () => !lista.isConnected);
    await valj(1, mappar.b1);
    await klicka("Lägg till två mappar till");
    // En ny mapp väljs alltid från början, inte från den senast valda.
    const ny = await oppnaVal(2);
    await vanta("systemdisken öppnad igen", () => ny.querySelector("input").value === "C:\\");
    // Knappen Nätverk frågar efter namnet, visar de delade mapparna och minns
    // datorn.
    const [, , server, delning] = mappar.delning.split("\\");
    await klicka("Nätverk", ny);
    const namn = await vanta("frågan om NAS", () => ny.querySelector(".nas input"));
    await klicka("Visa delade mappar", ny);
    kontrollera("tomt namn ger ett besked", ny.querySelector(".fel").textContent.includes("Skriv namnet"));
    namn.value = server;
    await klicka("Visa delade mappar", ny);
    await klicka(delning, ny);
    await vanta("delningen öppnad", () => ny.querySelector(".sokvag input").value === mappar.delning);
    await klicka("Nätverk", ny);
    await klicka(server, ny);
    await knapp(delning, ny);
    await klicka("Alla datorer och NAS:ar", ny);
    await vanta("den sparade datorn", () => ny.querySelector(`button[aria-label="Glöm ${server}"]`));
    await klicka("Avbryt", ny);
    await vanta("stängd ruta", () => !ny.isConnected);
    await valj(2, mappar.a2);
    await valj(3, mappar.b2);

    const privat = await vanta("mappträdet", () =>
      alla(".trad .gren").find((rad) => rad.textContent.includes("Privat")),
    );
    const [vanster, hoger] = alla(".cell", privat);
    kontrollera("Privat står under Källa", vanster.textContent === "Privat");
    kontrollera("Privat saknas under Mål", hoger.textContent === "Finns inte här");
    vanster.querySelector("input").click();
    kontrollera(
      "översta rutan är blandad på båda sidor",
      alla(".trad input").slice(0, 2).every((ruta) => ruta.indeterminate),
    );
    const bada = alla(".trad .gren").find((rad) => rad.textContent.includes("2010"));
    const rutor = alla("input", bada);
    rutor[1].click();
    kontrollera("2010 följs åt på båda sidor", rutor.length === 2 && !rutor[0].checked);
    rutor[0].click();
    kontrollera("2010 är vald igen", rutor.every((ruta) => ruta.checked));

    skriv("namn", "Prov");
    await klicka("Spara profil");
    await vanta("sparad", () => document.body.innerText.includes("Profilen är sparad"));
  }

  const vald = alla("#par .vald").map((e) => e.textContent);
  const vantade = [mappar.a1, mappar.b1, mappar.a2, mappar.b2];
  kontrollera("profilen har två par", JSON.stringify(vald) === JSON.stringify(vantade));
  kontrollera("profilens namn", document.getElementById("namn").value === "Prov");

  await klicka("Jämför");
  const vy = document.getElementById("resultatvy");
  await vanta("resultat", () => !vy.hidden);
  const [parval, typval] = [vy.querySelector(".parval"), vy.querySelector(".typval")];
  const byt = (falt, varde) => {
    falt.value = varde;
    falt.dispatchEvent(new Event("change"));
  };
  const svar = [0, 1].map((par) => {
    byt(parval, String(par));
    const oversikt = vy.querySelector(".oversikt");
    return {
      rader: Object.fromEntries(
        // Den första rutan i tabellhuvudet är tom.
        alla("tr", oversikt)
          .filter((rad) => rad.cells[0].textContent)
          .map((rad) => [rad.cells[0].textContent, rad.cells[1].textContent]),
      ),
      text: oversikt.innerText,
    };
  });

  // Mapparna är hopfällda, och antalet per sida syns med ord.
  const mapprad = (namn) => alla(".mapprad", vy).find((rad) => rad.innerText.includes(namn));
  byt(parval, "0");
  kontrollera("mapparna är hopfällda", alla(".mapprad", vy).length > 0 && alla(".filrad", vy).length === 0);
  kontrollera("det som skiljer räknas", mapprad("2006").innerText.includes("Skiljer 1"));
  mapprad("2006").click();
  mapprad("2010").click();

  // Kanten på listan går att flytta, här med piltangenten.
  const lista = vy.querySelector(".listyta");
  const bredd = lista.offsetWidth;
  vy.querySelector(".avdelare").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  kontrollera("listan blev bredare", lista.offsetWidth > bredd);

  // Den viktigaste raden visas först, och bilderna går att se på båda sidor.
  const detalj = vy.querySelector(".detalj");
  const namn = () => detalj.querySelector("h3").textContent;
  alla(".filrad", vy)[0].click();
  kontrollera("bilden med fel fotodatum är först", namn() === "bild.nef");
  svar[0].text += detalj.innerText;
  vy.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown" }));
  kontrollera("nedåtpilen går till nästa", namn() === "olika.jpg");
  await vanta("båda bilderna", () => alla("canvas[data-bild=ja]", detalj).length === 2);
  await vanta("miniatyrerna", () => alla(".filrad canvas[data-bild=ja]", vy).length >= 2);
  // Skillnaden beskrivs i ord, och uppgifterna ur bilderna står under dem.
  await vanta("beskrivningen", () => alla(".beskrivning li", detalj).length > 0);
  await vanta("uppgifterna ur bilderna", () => alla(".jamfor-tabell th", detalj).some((th) => th.textContent === "Bitdjup"));
  svar[0].beskrivning = detalj.querySelector(".beskrivning").innerText;
  byt(typval, "NEF");
  kontrollera("bara RAW visas", alla(".filrad", vy).length === 1);
  byt(typval, "");

  // En fil som bara finns på ena sidan har bara en bild. Film visas som en ruta.
  byt(parval, "1");
  kontrollera("filerna i källan räknas", mapprad("Öland").querySelector(".kalla").textContent === "Källa 3");
  mapprad("Öland").click();
  for (const film of ["film.avi", "film.mov"]) {
    const rad = alla(".filrad", vy).find((r) => r.innerText.includes(film));
    kontrollera(`en miniatyr för ${film}`, alla("canvas", rad).length === 1);
    rad.click();
    kontrollera(`en stor bild för ${film}`, alla("canvas", detalj).length === 1);
    await vanta(`bilden ur ${film}`, () => detalj.querySelector("canvas[data-bild=ja]"));
  }
  byt(parval, "0");

  // Inget är markerat från början. En fil och en hel mapp går att markera.
  const kopieraknapp = alla("nav button", vy).find((k) => k.textContent === "Kopiera");
  const filterknapp = (text) => alla(".filter button", vy).find((k) => k.textContent.startsWith(text));
  kontrollera("inget är markerat", kopieraknapp.disabled && !filterknapp("Markerade"));
  byt(parval, "1");
  await klicka("Markera", mapprad("Öland"));
  await klicka("Till Mål: 3 filer");
  await vanta("mappen markerad", () => filterknapp("Markerade")?.textContent.includes("3"));
  await knapp("✓ Till Mål", mapprad("Öland"));
  // Valet går att ångra direkt, och allt på en sida går att markera på en gång.
  await klicka("Ångra", mapprad("Öland"));
  kontrollera("ångrat", !filterknapp("Markerade") && mapprad("Öland").innerText.includes("Markera"));
  await klicka("Markera allt i Källa (3)", vy);
  await knapp("✓ Allt i Källa är markerat", vy);
  filterknapp("Markerade").click();
  mapprad("Öland").click();
  await klicka("Avmarkera", alla(".filrad", vy)[0]);
  await vanta("en fil avmarkerad", () => filterknapp("Markerade").textContent.includes("2"));
  await klicka("Avmarkera alla", vy);
  kontrollera("allt är avmarkerat", !filterknapp("Markerade") && kopieraknapp.disabled);
  await klicka("Markera allt i Källa (3)", vy);
  byt(parval, "0");
  kontrollera("det andra paret är omarkerat", kopieraknapp.disabled);
  if (alla(".filrad", vy).length === 0) mapprad("2010").click();
  alla(".filrad", vy).find((rad) => rad.innerText.includes("olika.jpg")).click();
  kontrollera("två versioner att välja mellan", alla(".versionsval button", detalj).length === 3);
  detalj.querySelector(".versionsval .mal").click();
  kontrollera("det står vad som ersätts", detalj.innerText.includes("Versionen i Mål kopieras till Källa. Filen i Källa ersätts"));
  const markena = alla(".versionsmarke", detalj).map((m) => m.textContent);
  kontrollera("bilderna är märkta", JSON.stringify(markena) === JSON.stringify(["Ersätts", "Används"]));
  await klicka("Låt båda vara", detalj);
  kontrollera("märkena är borta", !/Ersätts|Används/.test(detalj.innerText) && !filterknapp("Markerade"));
  detalj.querySelector(".versionsval .mal").click();
  kontrollera("märket syns i listan", alla(".filrad .marke", vy).length === 1);
  const oversikt = await knapp("Tillbaka till översikten", vy);
  kontrollera("knappen syns när en fil är öppen", !oversikt.hidden);
  oversikt.click();
  kontrollera("översikten visas utan knappen", oversikt.hidden && vy.querySelector(".oversikt"));

  if (steg === "oppna") {
    // Filtret ligger i en egen ruta.
    const filterruta = document.getElementById("filterruta");
    document.getElementById("visa-filter").click();
    kontrollera("filterrutan visas", filterruta.open && filterruta.innerText.includes("Ett mönster per rad"));
    document.getElementById("stang-filter").click();
    kontrollera("filterrutan stängs", !filterruta.open);
    const spara = async (format, mapp) => {
      await klicka("Spara rapport", vy);
      await klicka(format);
      const ruta = await vanta("mapprutan", () => document.querySelector("dialog.mappval"));
      ruta.querySelector("input").value = mapp;
      await klicka("Välj den här mappen", ruta);
      await vanta("stängd ruta", () => !ruta.isConnected);
    };
    const status = vy.querySelector("[role=status]");
    await spara("HTML, för att läsa", mappar.a1);
    await vanta("spärren för rapporten", () => status.textContent.includes("ingår i jämförelsen"));
    for (const format of ["HTML, för att läsa", "CSV, för Excel"]) {
      status.textContent = "";
      await spara(format, mappar.rapport);
      await vanta("sparad rapport", () => status.textContent.includes("Rapporten är sparad"));
    }
    // Kopiering är av tills den tillåts, och går att låta bli.
    await klicka("Kopiera 1 fil", vy);
    const fraga = await vanta("frågan om kopiering", () => document.querySelector("dialog.fraga"));
    const kryss = await vanta("rutan för kopiering", () => fraga.querySelector(".tillat input"));
    const vidare = alla("button", fraga).find((k) => k.textContent === "Fortsätt");
    kontrollera("kopiering är av från början", !kryss.checked && vidare.disabled);
    await klicka("Avbryt", fraga);
    await vanta("stängd fråga", () => !fraga.isConnected);
  }

  // Ett gammalt resultat får inte stå kvar när valen ändras.
  await klicka("Till mapparna", vy);
  kontrollera("mapparna visas igen", vy.hidden);
  await vanta("kopiering är av", () =>
    alla(".tillat").length === 2 &&
    alla(".tillat").every((r) => r.querySelector("input")?.checked === false && !r.querySelector("input").disabled),
  );

  // Resultatet finns kvar på engelska utan en ny jämförelse.
  bytSprak("en");
  await knapp("Compare");
  kontrollera("sidorna på engelska", alla("#par h2")[0].textContent === "Source");
  await klicka("Show the latest result");
  kontrollera("resultatet på engelska", vy.innerText.includes("To review") && !/[åäö]/.test(vy.querySelector(".oversikt table").innerText));
  await klicka("Back to folders", vy);
  bytSprak("sv");
  await knapp("Jämför");

  await klicka("Lägg till två mappar till");
  kontrollera("resultatet är borta", document.getElementById("visa-resultat").hidden);

  // En mapp på nätverket har en egen ruta, som visar hela sökvägen.
  await valj(4, mappar.a1);
  await valj(5, mappar.delning);
  const natverk = await vanta("rutan för nätverket", () => document.querySelector(".tillat .natverk"));
  kontrollera("nätverksmappens sökväg syns", natverk.innerText.includes(mappar.delning));
  kontrollera("nätverket är inte tillåtet", !natverk.querySelector("input").checked && natverk.querySelector("input").disabled);
  return svar;
};
