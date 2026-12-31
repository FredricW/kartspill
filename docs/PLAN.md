# Plan for full implementasjon

- **Sist oppdatert:** 2026-12-05
- **Status:** Teknologivalget er vedtatt. Ingen kode er skrevet.
- **Beslutningsgrunnlag:** [ADR 0001: Teknologivalg](adr/0001-teknologivalg.md)

## 1. Sammendrag

Spillet bygges i Rust som ett workspace med fem crates. En kjerne uten I/O eier all spillogikk. En egen renderer på wgpu tegner kartet fra ferdig triangulert geometri. egui og eframe gir grensesnitt, vindu og input på iOS, macOS, Linux og web. En datapipeline gjør åpne kartdata om til kartpakker som legges inn i appen, så spillet aldri trenger nett.

Tre valg bærer resten av planen:

1. **Egen kartrenderer i stedet for GPUI.** GPUI fikk iOS-støtte i oktober 2026, men mangler pinch-zoom på berøringsskjerm og må bygge alle stier på nytt på CPU i hver frame under zoom. Begrunnelsen står i [ADR 0001](adr/0001-teknologivalg.md).
2. **Kartversjoner ligger i datamodellen fra start.** Hver inndeling er en utgave med gyldighetsdato. Enheter har en identitet som overlever nye numre og nye utgaver, så fremdriften din følger med når kartet endres.
3. **Risikoen tas først.** Fase 0 beviser at samme kode tegner et ekte kommunekart flytende på iPhone, Mac, Linux og web før noe annet bygges.

Etter Fase 0 kan data, spillkjerne og renderer bygges parallelt. Første spillbare versjon er Fase 4: Europa og norske fylker i begge spillretninger på Mac, Linux og iPhone.

## 2. Mål og avgrensning

### Krav fra bestillingen

| Krav | Hvordan planen møter det |
| --- | --- |
| Tegnet med vektor | Polygoner tegnes som geometri på GPU og er skarpe på alle zoomnivåer. Ingen bildefliser. |
| iOS, macOS og Linux (Omarchy) | Én Rust-kodebase. Wayland er førstevalg på Linux. |
| Høy ytelse, føles native | Statisk geometri på GPU, tegning bare når noe endrer seg, mål om 120 fps under zoom. |
| Web skal være mulig | Kjernen og rendereren kompileres til WebAssembly i CI fra første dag. Web-skallet kommer i Fase 8. |
| Navn til sted, og sted til navn | To spillmoduser i samme spillmotor (kapittel 9). |
| Verdensdeler med land | Kartpakken `verden` med ett kart per verdensdel. |
| Norge med fylker og kommuner | Kartpakken `norge` med nivåene kommune, fylke og landsdel. |
| Kartversjoner | Utgaver med gyldighetsdato, stabil identitet og endringslogg (kapittel 5). |
| Landemerker senere | Formatet har plass til punkter fra versjon 1. Spillmodusen kommer i Fase 9. |
| Fungerer offline | All data ligger i appen. Det eneste som hentes, er ruter mellom adresser, når spilleren ber om det (kapittel 13). |

### Tolkninger

Bestillingen åpner for flere lesninger. Planen bygger på disse, og de er billige å endre nå:

- **«Plassere» betyr å trykke på riktig område.** For punkter betyr det å sette en nål. Å dra et omriss på plass som i et puslespill er en mulig senere modus.
- **«Verdensdeler» betyr ett kart per verdensdel der landene er spørsmålene.** Å plassere selve verdensdelene på et verdenskart faller ut av grupperingsmodellen og tas med.
- **Kommuner kan spilles for hele landet eller ett fylke om gangen.** 357 kommuner i én runde er for mye for de fleste.
- **Bokmål er hovedspråk, engelsk kommer som nummer to.**

### Ikke med i versjon 1

- Android og Windows. Arkitekturen stenger dem ikke ute.
- Kontoer, synkronisering, flerspiller og telemetri.
- Nedlasting av nye kartpakker over nett. Formatet tillater det senere.
- Gatekart og bildefliser. Terreng finnes bare som et grovt relieff og noen få grove lag for høyde, skog, tettbebyggelse og innsjøer, og elvene og veiene som streker (kapittel 8).
- Spilling med skjermleser.

## 3. Teknologivalg

| Lag | Valg | Begrunnelse |
| --- | --- | --- |
| Språk | Rust, stabil kanal | Én kodebase for alle mål, også WebAssembly. |
| Kartrendering | Egen renderer på wgpu | Geometrien ligger i statiske buffere. Zoom endrer én transformasjon. Bruker bare det WebGL2 også har. |
| Grensesnitt og skall | egui 0.38 med eframe | Dekker gester, trygt område og tastatur på iOS, og WebGPU eller WebGL2 på web. Kan testes uten skjerm. |
| Vindu og input | winit 0.30 gjennom eframe | Wayland, macOS og iOS. |
| Datapipeline | Rust-verktøy, mapshaper og GDAL | mapshaper forenkler uten å lage glipper mellom naboer. GDAL trengs for å lese Kartverkets FGDB-filer. Begge brukes bare når data bygges, aldri i appen. |
| Filformat | Egen kartpakke, serialisert med postcard | Lite, raskt å lese og enkelt å versjonere. |

**wgpu-versjonen følger egui.** egui 0.38 bruker wgpu 30, mens nyeste er 31. Versjonen settes ett sted i workspace-et og løftes sammen med egui.

**Hvis eframe ikke holder på iOS**, finnes det to trinn til med samme grensesnittkode: egen winit-løkke, og til slutt et lite UIKit-skall som sender berøring til Rust. Se ADR-en.

## 4. Arkitektur

```text
                 ┌──────────────────────────────────────────────┐
                 │ kart-app   eframe-skall, lagring, lyd,       │
                 │            haptikk, inngang per plattform    │
                 └───────────────┬──────────────────────────────┘
                                 │
                 ┌───────────────▼──────────────────────────────┐
                 │ kart-ui    skjermer, komponenter, tema,      │
                 │            språk, kartvisning (egui)         │
                 └───────┬──────────────────────┬───────────────┘
                         │                      │
          ┌──────────────▼─────────┐   ┌────────▼────────────────┐
          │ kart-render            │   │ kart-core               │
          │ wgpu: flater, grenser, ├──►│ modell, kartpakke,      │
          │ markører, detaljnivå   │   │ spillmotor, treffsjekk, │
          └────────────────────────┘   │ kamera, fremdrift       │
                                       └────────▲────────────────┘
                                                │
                                       ┌────────┴────────────────┐
                                       │ kart-tools              │
                                       │ pipeline, validering,   │
                                       │ forhåndsvisning         │
                                       └─────────────────────────┘
```

### Crates

| Crate | Ansvar | Får ikke bruke |
| --- | --- | --- |
| `kart-core` | Domenemodell, lesing og skriving av kartpakker, spillmotor, treffsjekk, kameramatematikk, navnesammenligning, fremdrift. | Filer, klokke, tilfeldighet uten frø, wgpu, egui, winit, `unsafe`. |
| `kart-render` | Tegner et kart med wgpu. Får enhet, kø og mål utenfra. | egui, winit. |
| `kart-ui` | Skjermer, komponenter, tema, tekster, og limet mellom egui og rendereren. | eframe, plattformkode. |
| `kart-app` | eframe-appen, lagring, lyd, haptikk og inngangspunkt for skrivebord, iOS og web. | Spilleregler. |
| `kart-tools` | Kommandolinjeverktøy som henter kilder, bygger og validerer kartpakker og lager forhåndsvisninger. | Kjører aldri i appen. |

### Regler som holder arkitekturen ren

- **Kjernen er en tilstandsmaskin.** Den tar imot handlinger og gir tilbake ny tilstand og en liste med effekter (lyd, haptikk, lagring, kamerabevegelse). Den gjør aldri effektene selv. Da kan en hel runde spilles i en test.
- **Tid og tilfeldighet kommer utenfra.** Klokken og frøet sendes inn, så utgavevalg og spørsmålsrekkefølge kan testes.
- **Rendereren kjenner ikke spillet.** Den får et kart, et kamera og en farge per område.
- **Grensesnittet er en funksjon av tilstanden.** Skjermene leser tilstand og sender handlinger.
- **`kart-core` og `kart-render` skal alltid kompilere til `wasm32-unknown-unknown`.** CI sjekker det fra Fase 0.

### Mappestruktur

```text
kartspill/
├─ Cargo.toml                 workspace, felles avhengigheter og lint-regler
├─ crates/                    de fem crate-ene
├─ data/
│  ├─ datasets/               definisjoner av datasett, utgaver og brett (TOML)
│  ├─ registry/               stabile enhets-ID-er (genereres, sjekkes inn)
│  ├─ overrides/              håndrettede navn, skrivemåter og koblinger
│  └─ sources.lock.toml       adresse, sjekksum, lisens og hentedato per kilde
├─ assets/
│  ├─ packs/                  ferdige kartpakker (sjekkes inn)
│  └─ fonts/
├─ platforms/                 ios/, macos/, linux/, web/
└─ docs/
```

## 5. Domenemodell og kartversjoner

### Begreper

| Begrep | I koden | Betydning | Eksempel |
| --- | --- | --- | --- |
| Datasett | `Dataset` | En samling som lever over tid | Norges administrative inndeling |
| Utgave | `Edition` | Datasettet slik det gjelder fra en dato. Dette er «kartversjonen». | Norge fra 2026-01-01 |
| Nivå | `Level` | Et lag i hierarkiet i en utgave | kommune, fylke, landsdel |
| Enhet | `Entity` | Noe det kan spørres om, med identitet på tvers av utgaver | Bergen kommune |
| Forekomst | `Feature` | Enheten slik den er i én utgave: kode, navn og form | Bergen med nummer 4601 |
| Kart | `MapGeometry` | Geometrien til en utgave i én projeksjon og ett utsnitt | Europa i flatetro asimutalprojeksjon |
| Brett | `Board` | Det spilleren velger: kart, nivå og utvalg | Kommuner i Vestland |
| Kartpakke | `Pack` | Én fil med én utgave: nivåer, kart og brett | `norge-2026.kartpack` |
| Runde | `Session` | Én gjennomspilling av et brett i én modus | 20 spørsmål, finn på kartet |

### Tre versjonsakser

De tre må ikke blandes sammen:

| Akse | Eksempel | Endres når |
| --- | --- | --- |
| Utgave | `norge@2026-01-01` | Virkeligheten endres: grenser, navn eller numre |
| Revisjon | `rev 3` | Vi retter eller forbedrer dataene for samme utgave |
| Formatversjon | `format 1` | Filformatet endres |

Appen leser gjeldende formatversjon og den forrige. `kart-tools` kan bygge eldre utgaver på nytt i nytt format.

### Ett geometrilag, flere nivåer

Hver utgave har ett lag med minste enheter: kommuner i Norge og land i verden. Høyere nivåer er grupperinger av disse. Et fylke er mengden av kommunene sine, og en verdensdel er mengden av landene sine.

Det gir fire ting gratis:

- **Fylkeskartet og kommunekartet er garantert like i grensene**, fordi de er samme geometri.
- **Nye nivåer koster bare en tabell.** Landsdeler i Norge og regioner som Vest-Afrika og Karibia blir egne brett.
- **Delbrett krever ikke egne data.** «Kommuner i Vestland» er kommunekartet med et filter og et kamerautsnitt.
- **Grenselinjer tegnes riktig per nivå.** Hver delte grense vet hvilke enheter den skiller, så fylkesbrettet tegner bare grensene mellom fylker.

Land som ligger i to verdensdeler, som Russland, Tyrkia og Kasakhstan, legges i én verdensdel i grupperingen, men kan spørres om på begge verdensdelskartene. Valget ligger i en datafil.

### Stabil identitet

Kommunenumre er ikke stabile. Bergen hadde nummer 1201 til og med 2019 og har 4601 fra 2020. Drammen har hatt tre numre siden 2019. Fremdrift kan derfor ikke lagres på nummer.

- **Hver enhet får en ID fra et register i repoet** (`data/registry/`). ID-en tildeles én gang, betyr ingenting i seg selv, og blir aldri endret eller brukt om igjen.
- **Samme enhet i ny utgave beholder ID-en.** Pipelinen kobler forekomster til enheter i denne rekkefølgen: SSBs endringstabell for numre, deretter likt navn og tilnærmet lik form. Et nytt nummer alene gir ikke ny enhet.
- **Sammenslåinger og delinger gir nye enheter** med lenker til forgjengerne.
- **Fremdrift følger enheten.** Når en enhet erstattes av en ny med samme navn, arves fremdriften. Vest-Lofoten starter på null, mens et Ålesund som har fått endret grense, beholder sin.
- **Koblingene kan overstyres for hånd** i `data/overrides/`. Pipelinen skriver ut en endringslogg mellom to utgaver, som leses gjennom før den sjekkes inn.

### Valg av utgave i appen

- **Automatisk er standard.** Appen bruker utgaven med seneste gyldighetsdato som ikke ligger frem i tid, målt mot enhetens klokke. Det krever ikke nett.
- **Kommende utgaver kan ligge klare.** En utgave med gyldighetsdato 2028-01-01 tas i bruk av seg selv den dagen.
- **Brukeren kan låse en utgave** i innstillingene, for eksempel for å øve på fylkene fra 2020.
- **Når gjeldende utgave skifter**, viser appen hva som er nytt og tilbyr en runde med bare endringene.
- **Hvert resultat lagres med utgaven det ble spilt på.**

### Utgaver for Norge

Tallene er hentet fra SSBs klassifikasjoner 131 og 104 den 2026-12-05.

| Gyldig fra | Fylker | Kommuner | Hva som endret seg | I planen |
| --- | --- | --- | --- | --- |
| 2028-01-01 | 15 | 356 | Moskenes og Vestvågøy blir Vest-Lofoten (1876). Gran flyttes fra Innlandet til Akershus og får nummer 3244. | Fase 6, bygges fra oppskrift |
| 2026-01-01 | 15 | 357 | Små arealer flyttet mellom Indre Østfold og Nordre Follo og Vestby. Flerspråklige navn for Oslo, Steinkjer og Lyngen. | Fase 1, gjeldende |
| 2024-01-01 | 15 | 357 | Viken, Vestfold og Telemark og Troms og Finnmark ble delt. Haram ble skilt ut fra Ålesund. | Kan legges til |
| 2020-01-01 | 11 | 356 | Regionreformen. | Fase 6 |
| 2018-01-01 | 18 | 422 | Trøndelagsfylkene ble slått sammen. | Kan legges til |
| Før 2018 | 19 | – | Inndelingen de fleste voksne lærte. | Kan legges til |

Tallet 356 for 2028 er regnet ut fra endringene og er ikke en publisert størrelse.

### Slik beskrives en kommende utgave

Begge endringene i 2028 kan utledes av 2026-geometrien. Utgaven kan derfor bygges nå og bygges på nytt fra Kartverkets data når de kommer, som en ny revisjon av samme utgave.

```toml
# data/datasets/norge/editions/2028.toml
valid_from = "2028-01-01"
derive_from = "2026"

[[merge]]
from = ["1860", "1874"]          # Vestvågøy og Moskenes
into = { code = "1876", name = "Vest-Lofoten" }

[[move]]
unit = "3446"                    # Gran
new_code = "3244"
new_parent = "32"                # fra Innlandet til Akershus
```

Oppskrifter finnes bare i pipelinen. Appen leser alltid komplette kartpakker.

## 6. Datakilder og lisenser

| Innhold | Kilde | Lisens | Bekreftet 2026-12-05 |
| --- | --- | --- | --- |
| Kommune- og fylkesgrenser | Kartverket, «Administrative enheter kommuner» og «fylker» | CC BY 4.0 | Oppdateres årlig. Referansedato 2026-01-01. Fast nedlastingsadresse for GeoJSON i EPSG:25833. |
| Eldre inndelinger | Kartverket, «Administrative enheter – historiske versjoner» | CC BY 4.0 | 37 datasett. Samlet per år for 1997–2018, og egne for kommuner og fylker for 2019–2026. |
| Bydeler | Kartverket, «Statistiske enheter grunnkretser», og SSB Klass, klassifikasjon 103 | CC BY 4.0 og NLOD 2.0 | Lagt til 2026-12-13. 34 enheter i Oslo, Bergen og Stavanger, og brettene spør om 30 av dem. SSB har en tabell over hvilken bydel hver grunnkrets hører til. Kystlinjen er N250. De åtte bydelene Oslo får i 2028, er åtte enheter til, etter koblingstabellen fra Oslo kommune, som ikke oppgir lisens. Ålesund har 21 områder vi har satt sammen av grunnkretser selv, fordi byen ikke har bydeler. |
| Jernbane og stasjoner | Bane NOR, «Jernbane – Banenettverk», og rutedataene til Entur | NLOD | Lagt til 2026-12-13. Banenettverket er utgaven fra 6. mars 2025, med navn på banene og om de er i drift. Rutedataene sier hvilke stasjoner togene stopper på: 336. Togene på Ofotbanen står ikke i dem. Valgene står i `data/datasets/POLICY-baner.md`. |
| Folketall i byer og steder | SSB, «Tettsteder 2026» og tabell 14216 | NLOD | Lagt til 2026-12-28. Folketallet per 1. januar 2026 i den delen av tettstedet som ligger i stedets kommune. Se `data/datasets/POLICY-steder.md`. |
| Kraftverk og kraftnett | NVE, «Vannkraft», «Vindkraftverk» og «Nettanlegg utbygd» | NLOD | Lagt til 2026-12-24. Alle 1831 vannkraftverk og vindkraftverk i drift, og transmisjonsnettet. Se `data/datasets/POLICY-kraft.md`. |
| Svalbard og Jan Mayen | Norsk Polarinstitutt, kartdata (S1000, S250 og J50) og stedsnavn (S0 og J0) | CC BY 4.0 | Lagt til 2026-12-13. Lastes ned som filer fra data.npolar.no. Lisensen står i DataCite for hvert datasett og i lisensfilen som følger med, og den filen skal følge avledede data. 27 øyer, og rundt 470 steder valgt etter målestokken navnet står i. Høyden til fjell slås opp i stedsnavnregisteret på nett. |
| Kystlinje og hav | Kartverket, N250 og N1000 Kartdata | Åpne data | N1000 har lagene `N1000_Arealdekke_omrade`, `N1000_Arealdekke_grense` og `N1000_AdministrativeOmråder_omrade`. Bare FGDB, GML, PostGIS og SOSI. |
| Numre, navn og endringer over tid | SSB Klass, klassifikasjon 131 og 104 | SSBs vilkår, bekreftes i Fase 1 | API-et gir alle utgaver med gyldighetsdato og en endringstabell mellom to datoer. |
| Landegrenser | Natural Earth 5.1.2, 1:10 mill. | Fritt, ingen vilkår | Siste utgivelse er fra mai 2022. |
| Innsjøer og elver på kartene | Innsjøer fra N250 (Kartverket) og elver fra ELVIS (NVE) i Norge, Norsk Polarinstitutt for Svalbard og Jan Mayen, og Natural Earth ellers | CC BY 4.0, NLOD og fritt | Lagt til 2026-12-28 som terrenglag. Se `data/terrain/POLICY-terreng.md`. |
| Delstatene i USA | Natural Earth 5.1.2, 1:10 mill., delstater og provinser uten de store innsjøene, og folketall fra U.S. Census Bureau | Fritt, ingen vilkår | Lagt til 2026-12-13. 50 delstater og Washington D.C. Laget har første forvaltningsnivå i alle land. Folketallet er anslaget per 1. juli 2025. |
| Hav | Natural Earth 5.1.2, `ne_10m_geography_marine_polys`, og navn fra Wikidata | Fritt og CC0 | Lagt til 2026-12-13. 306 flater som dekker alt hav uten overlapp, fra verdenshavene ned til enkeltfjorder. 271 av dem peker til Wikidata. Kartet har 63 av dem som enheter. |
| Høyde og havdybde | ETOPO 2022 fra NOAA, 60, 30 og 15 buesekunder | Fritt, ber om å bli sitert | Lagt til 2026-12-07. To filer for hele verden og fire ruter over Norge. |
| Høydene i 3D i Norge | Nasjonal høydemodell (DTM) fra Kartverket, hentet med 50 meter mellom høydene | CC BY 4.0 | Lagt til 2026-12-30. Hentes i 105 ruter fra WCS-tjenesten, 400 MB til sammen. |
| Høydene i 3D på Svalbard og Jan Mayen | Terrengmodellene DTM 50 og DTM 5 fra Norsk Polarinstitutt | CC BY 4.0 | Lagt til 2026-12-30. Lastes ned fra Geonorge. |
| Skog og tettbebyggelse | Kartverket, skog fra N250 og tettbebyggelse fra N1000, og byflatene i Natural Earth | CC BY 4.0 og fritt | Lagt til 2026-12-07. Natural Earth har ikke skog. |
| Flagg, fylkesvåpen og kommunevåpen | Wikimedia Commons, valgt med Wikidata | Offentlig eiendom og CC0, og åtte filer med CC BY eller CC BY-SA | Lagt til 2026-12-09. 233 flagg, 15 fylkesvåpen og 357 kommunevåpen. Opphav og lisens per fil står i `data/emblems/kilder-*.json`. |
| Landnavn på norsk og engelsk | Unicode CLDR | Unicode-lisensen | Ikke hentet i dag. |
| Skrift | Inter | SIL OFL 1.1 | Ikke hentet i dag. |

Navngiving av Kartverket, Norsk Polarinstitutt og SSB vises på en egen skjerm i appen, i README og i metadataene til hver kartpakke.

### Fallgruver i dataene

Disse er sett i dataene i dag, og hver av dem må løses i pipelinen:

- **Kommuneflatene inneholder sjø.** Kartverket skriver at kommunefilen «inneheld grunnlinje og 1 nautisk mil langs kysten». De 357 kommunene består av bare 365 polygoner, altså uten øyer og fjorder. Flatene må klippes mot hav før de ligner kartet folk kjenner.
- **Det ferdig kystklippede datasettet er lagt ned.** «Norske fylker og kommuner illustrasjonsdata (klippet etter kyst)» ble avviklet 5. august 2025, med alle historiske versjoner. Det var uoffisielt og vedlikeholdes ikke lenger. Vi må klippe selv.
- **Kommunefilen har UTF-8 BOM** og er 74 MB utpakket. Den blander 357 flater og 27 380 grenselinjer i én samling, med 1,5 millioner punkter til sammen.
- **Grenselinjene er merket med type**, for eksempel `Fylkesgrense`. Det kan brukes til å skille kommunegrense, fylkesgrense og riksgrense.
- **Offisielle navn er flerspråklige.** Oslo kommune heter offisielt «Oslo - Oslove» fra 2026, og Finnmark fylke heter «Finnmark - Finnmárku - Finmarkku». Spillet må vise ett navn om gangen og godta alle som svar.
- **Natural Earth er ikke oppdatert siden 2022.** Grensene holder, men navn må komme fra CLDR.

Disse er kjente fallgruver som ikke er sjekket i dag, og som bekreftes i Fase 1:

- **Omstridte områder.** Natural Earth tegner dem etter hvem som kontrollerer dem, og har egne varianter per synspunkt. Hvilken variant vi bruker, og hva som rettes for hånd, er et redaksjonelt valg som skrives ned (se under).
- **Datolinjen.** Russland, Fiji og Aleutene krysser 180 grader. Projeksjonen må klippe riktig, ellers trekkes det streker tvers over kartet.
- **Manglende landkoder.** Feltet `ISO_A3` i Natural Earth er `-99` for blant annet Frankrike og Norge. Pipelinen bruker `ADM0_A3` og en rettetabell.

### Redaksjonelle valg for verdenskartet

Disse skrives ned i `data/datasets/POLICY-verden.md` og ligger som data, ikke som kode:

- **Hvilke land det spørres om.** Forslag: de 193 medlemslandene i FN, pluss Vatikanstaten, Palestina og Kosovo, som Norge anerkjenner. Det gir 196. Taiwan, Vest-Sahara og avhengige områder tegnes, men det spørres ikke om dem.
- **Omstridte grenser** tegnes slik norske myndigheter ser dem.
- **Verdensdel for land som ligger i to.**
- **Oversjøiske områder** som Fransk Guyana tegnes som en del av moderlandet og er ikke egne spørsmål.

## 7. Datapipeline

Pipelinen kjøres av `kart-tools` og bare når data skal bygges. Resultatet sjekkes inn. Den som bygger appen trenger verken GDAL, mapshaper eller nett.

### Steg

| Steg | Hva som skjer |
| --- | --- |
| 1. Hent | Laster ned kilder til `.cache/`, sjekker dem mot `data/sources.lock.toml` og stopper hvis sjekksummen har endret seg. |
| 2. Normaliser | Fjerner BOM, skiller flater fra linjer, oversetter egenskaper til vårt skjema og sjekker antallet mot SSB. |
| 3. Landmaske | Trekker hav fra kommuneflatene. Fjerner småøyer under en terskel, men beholder alltid den største flaten til hver enhet. |
| 4. Projiser | Norge beholder EPSG:25833. Verdensdelene får hver sin flatetro asimutalprojeksjon, og hele verden får Equal Earth. Datolinjen klippes. |
| 5. Topologi og detaljnivå | mapshaper bygger delte grenser og forenkler til tre eller fire detaljnivåer. Naboer forenkles likt, så det ikke oppstår glipper. |
| 6. Klassifiser grenser | Hver delt grense får vite hvilke enheter den skiller og om den er kyst, riksgrense, fylkesgrense eller kommunegrense. |
| 7. Grupper | Kommune til fylke fra de to første sifrene i nummeret. Landsdeler og verdensdeler fra tabeller. |
| 8. Triangulér | Hver flate deles i trekanter. Summen av trekantene sjekkes mot arealet til flaten. |
| 9. Ankerpunkter | Etikettpunkt per enhet, og merke på enheter som er for små til å treffe. |
| 10. Navn | Navn per språk, godkjente skrivemåter og håndrettinger fra `data/overrides/`. |
| 11. Omgivelser | Naboland og store innsjøer som bakgrunn det ikke kan trykkes på. |
| 12. Register | Kobler forekomster til enheter, tildeler nye ID-er og skriver endringslogg mot forrige utgave. |
| 13. Skriv og kontroller | Skriver kartpakken, kjører valideringen og lager forhåndsvisninger. |

### Valg som tas i Fase 1

**Kilde for Norges geometri.** To veier prøves mot hverandre med forhåndsvisninger:

- **Vei A:** Kartverkets nøyaktige grenser minus hav fra N250, forenklet av oss til alle detaljnivåer.
- **Vei B:** De ferdig generaliserte administrative flatene i N250 og N1000, klippet mot hav i samme serie. Da har Kartverkets kartografer gjort forenklingen.

Vei B er å foretrekke hvis innholdet i lagene holder. Bare lagnavnene er sett så langt, fordi innholdet krever GDAL.

**Detaljnivå og største zoom.** Norskekysten har så mange øyer og fjorder at antall punkter må styres. Tre ting bestemmer det: toleransen per detaljnivå, terskelen for småøyer og hvor langt inn det går an å zoome. De settes ved å måle på ekte data, med et mål om høyst 500 000 punkter i fineste nivå.

### Validering

Bygget stopper hvis ett av disse feiler:

- **Antall.** Hver utgave har så mange enheter som SSB sier: 357 kommuner og 15 fylker for 2026.
- **Topologi.** Alle ringer er lukket, ingen flater overlapper, og ingen glipper finnes mellom naboer etter forenkling.
- **Triangulering.** Trekantene dekker flaten innenfor en liten toleranse.
- **Navn.** Hver enhet har navn på bokmål og engelsk, og alle tegn i alle navn finnes i skriften vi leverer.
- **Identitet.** Hver forekomst peker på en enhet i registeret, og ingen ID er brukt to ganger i samme nivå.
- **Naboskap.** Kjente naboer stemmer, for eksempel at Norge grenser til Sverige, Finland og Russland.
- **Gjentakbarhet.** To bygg av samme kilder gir filer som er like byte for byte.

### Forhåndsvisning

`kart-tools preview` tegner hvert kart og hvert detaljnivå til bilde. Bildene brukes til å se over dataene før de sjekkes inn, og de lar agenter kontrollere resultatet uten å starte appen.

### Slik oppdateres kartet når grenser endres

1. Legg til en utgavefil med gyldighetsdato og enten en kilde eller en oppskrift.
2. Kjør `kart-tools build norge 2028`.
3. Les endringsloggen og se over forhåndsvisningene.
4. Rett eventuelle koblinger og navn i `data/overrides/`.
5. Sjekk inn kartpakken og registeret, og gi ut en ny versjon av appen.

Kildefilene bør i tillegg lagres et varig sted, for eksempel som vedlegg til en utgivelse i repoet. Kartverkets faste adresser peker alltid på nyeste årgang, så gamle bygg kan ellers ikke gjentas.

## 8. Kartpakkeformatet

En kartpakke er én fil med et lite hode og en nyttelast serialisert med postcard.

```rust
pub struct Pack {
    pub meta: PackMeta,          // datasett, utgave, revisjon, kilder og lisenser
    pub levels: Vec<Level>,      // 0 er minste enhet, deretter grupperinger
    pub maps: Vec<MapGeometry>,  // ett per projeksjon og utsnitt
    pub boards: Vec<Board>,      // det spilleren kan velge
}

pub struct Feature {
    pub entity: EntityId,        // stabil på tvers av utgaver
    pub code: String,            // kommunenummer eller landkode
    pub names: Names,            // per språk, med godkjente skrivemåter
    pub parent: Option<u32>,     // indeks i nivået over
}

pub struct MapGeometry {
    pub projection: Projection,
    pub bounds: Rect,
    pub lods: Vec<Lod>,            // fra grovest til finest
    pub anchors: Vec<Anchor>,      // etikettpunkt og eventuelt merke
    pub context: Vec<ContextLayer>,
    pub points: Vec<PointFeature>, // landemerker, tomt i versjon 1
}

pub struct Lod {
    pub tolerance: f32,          // største forenklingsfeil i kartenheter
    pub vertices: Vec<i32>,      // x og y, delta-kodet
    pub arcs: Vec<Arc>,          // delt grense: enhet til venstre og høyre, klasse
    pub shapes: Vec<Shape>,      // per minste enhet: ringer og trekanter
}
```

**Steder ligger som egne nivåer.** Formatet som er bygd, har ikke feltet `points`. Et punktnivå er et vanlig nivå med `backdrop` satt til flatenivået som tegnes bak, og stedet til hvert punkt ligger i `anchors`. Da virker brett, spørsmål og svaralternativer likt for flater og steder.

**Streker ligger også som egne nivåer.** Et linjenivå, som jernbanelinjene, har `backdrop` som et punktnivå og `lines` satt. Strekene til hver forekomst ligger i `MapGeometry::lines`, og etikettpunktet i `anchors` står midt på den lengste. En strek svares på med et trykk nær den eller ved å velge navnet. «Plasser» faller bort, for en strek har ikke ett sted å måle avstanden til. Spillskjermen tegner strekene selv, oppå kartet, i fargen til svaret.

Valgene bak formatet:

- **Koordinatene er heltall i et rutenett per kart**, lagret som forskjeller fra forrige punkt. postcard lagrer små tall i én byte, så filene blir små uten egen komprimering.
- **Delte grenser lagres én gang.** Det sparer plass og gjør at grenselinjer tegnes én gang.
- **Trekantene lages når pakken bygges.** Da kan de valideres, og appen slipper arbeidet ved oppstart.
- **Projeksjonen følger med**, så appen kan gå mellom et sted på kartet og lengde- og breddegraden. Gradnettet bak kartet bruker den, og et landemerke kan plasseres med den senere. Den står i datasettdefinisjonen som `projection` og må være den `tools/pipeline/build.sh` projiserer kartet med: UTM for Norge, Lamberts flatetro asimutalprojeksjon for verdensdelene og byene, og Equal Earth for hele verden.
- **Hodet har et kjennemerke og en formatversjon**, så en gammel app kan avvise en fil den ikke forstår med en ordentlig feilmelding.
- **En liten katalog legges ved siden av pakkene.** Den lister brett, utgaver og omriss til miniatyrer, så startskjermen kan tegnes uten å lese hele pakker.

Mål for størrelse: høyst 8 MB per kartpakke. Trekantene er den største delen. Blir pakkene for store, kan trianguleringen flyttes til appen, mot at et brett åpner litt tregere.

### Terrenglag

Høyde, isbreer, skog, tettbebyggelse og innsjøer tegnes oppå flatene som hjelp til å kjenne seg igjen, og elvene, veiene, jernbanen og kraftnettet som streker oppå dem igjen. De ligger i egne filer i `assets/terrain`, med samme oppbygning som en kartpakke: et hode, og innholdet serialisert med postcard.

```rust
pub struct Terrain {
    pub name: Names,             // hva lagene dekker, som «Norge»
    pub sources: Vec<Source>,
    pub regions: Vec<Region>,    // ett per projeksjon og utsnitt
}

pub struct Region {
    pub maps: Vec<String>,       // kartene lagene passer til, som `datasett/kart`
    pub unit: f32,
    pub layers: Vec<Layer>,      // i den rekkefølgen de tegnes
    pub roads: Vec<RoadLayer>,   // elvene først, så veiene, jernbanen og kraftnettet
    pub heights: Option<HeightMap>, // høydene i lag av fliser, for 3D
    pub depths: Option<DepthMap>,   // dybdene i havet rundt, for 3D
}

pub struct Layer {
    pub kind: LayerKind,         // Elevation(meter), Forest, Urban, Ice eller Lake
    pub vertices: Vec<i32>,      // x og y, delta-kodet
    pub triangles: Vec<i32>,     // indekser, delta-kodet
}

pub struct RoadLayer {
    pub class: RoadClass,        // Main, Minor, Rail, Power eller River
    pub vertices: Vec<i32>,      // x og y, delta-kodet
    pub lines: Vec<u32>,         // antall punkter i hver vei
}
```

- **Lagene ligger utenfor kartpakkene.** Fjellene flytter seg ikke når en kommunegrense gjør det. Alle utgaver av et kart deler derfor lagene, og de tre kartene over Norge har ett sett.
- **Et kart finner lagene sine på navnet.** En test i `kart-app` stopper bygget hvis et kart mangler lag eller et sett viser til et kart som ikke finnes.
- **Høydelagene ligger oppå hverandre.** Et lag er alt land fra en høyde og oppover. Da møtes aldri to lag kant i kant, og det blir ingen sprekker mellom dem.
- **Lagene er klippet mot landet når de bygges.** Rendereren trenger ingen maske.
- **Isbreer er et eget slag lag.** Det kom til med Svalbard og står sist i `LayerKind`, så filene som fantes fra før leses uendret og formatversjonen er den samme.
- **Veiene har to klasser.** Spilleren velger mellom ingen veier, hovedveiene og alle. Hovedveiene er forvalgt, for de er nok til å kjenne seg igjen og lar kartet være enkelt. Veinettet til veimodusen ligger for seg i kartpakken, for det må henge sammen og ha ferjene med. Veiene her er bare til å se på, og er forenklet mer.
- **Jernbanen er en tredje klasse streker.** Den tegnes med sviller på tvers, så den skiller seg fra veiene på formen og ikke bare på fargen. Svillene ligger fast på kartet, og avstanden mellom dem dobles og halveres med målestokken (`kart_render::Ties`). Den har sin egen bryter og er slått av til vanlig. Brett som spør om stasjoner viser den uansett, for stasjonene ligger langs den. Stasjonene selv er steder i kartpakken.
- **Innsjøene og elvene er på til vanlig, med hver sin bryter.** Innsjøene er et lag flater (`LayerKind::Lake`) over de andre, og elvene en klasse streker (`RoadClass::River`) under veiene. De har samme dekkende farge. Et brett som spør om innsjøer viser ikke laget (`Layers::on_board`), for der er innsjøene flatene det spørres om.

Valgene i dataene står i `data/terrain/POLICY-terreng.md`.

### Emblemer

Flagget til et land og våpenet til et fylke eller en kommune ligger i egne filer i `assets/emblems`, med samme oppbygning som en kartpakke.

```rust
pub struct Emblems {
    pub sources: Vec<Source>,
    pub sets: Vec<Set>,          // ett per nivå i et datasett
}

pub struct Set {
    pub dataset: String,         // som `norge`
    pub level: String,           // id-en til nivået, som `kommune`
    pub kind: Kind,              // Flag eller Arms
    pub images: Vec<Image>,
}

pub struct Image {
    pub entity: String,          // enheten i registeret
    pub width: u16,
    pub height: u16,
    pub png: Vec<u8>,
}
```

- **Bildene hører til enheten, ikke utgaven.** Bergen har samme våpen med nummer 1201 og 4601. Alle utgaver av et datasett deler derfor filen.
- **Bildene er punktgrafikk.** Tegningene på Commons er laget for hånd og har alt fra to flater til tusenvis av punkter, så de lar seg ikke tegne som kartet. De lagres 120 piksler høye for flagg og 144 for våpen, som PNG med en tabell på 64 farger. Det gir rundt 1,3 MB for alle 605.
- **Kjernen pakker ikke ut bildene.** `kart-ui` gjør det første gang et bilde vises.
- **Et sted låner emblemet til enheten med samme kode**, så en hovedstad vises med flagget til landet.
- **En test i `kart-ui` stopper bygget** hvis noe det spørres om på et brett med emblemer, mangler bilde.

Valgene i dataene står i `data/emblems/POLICY-emblemer.md`.

## 9. Spillmotoren

### Moduser

| Modus | Du får | Du gjør | Svarform |
| --- | --- | --- | --- |
| Finn på kartet | Et navn | Trykker på området eller stedet | Trykk |
| Hva heter dette? | Et uthevet område | Velger eller skriver navnet | Fire valg, eller fritekst |
| Plasser | Et navn | Setter en nål så nær stedet du kan | Nål, og poeng etter avstand |
| Reise | Stoppet du står på langs en bane eller vei | Sier hvilket stopp som kommer etter, før toget er der | Fire valg, eller fritekst |
| Underveis | Stoppet du er på vei fra, med den virkelige posisjonen | Sier hvilket stopp som kommer etter, før du er der | Fire valg, eller fritekst |
| Øving | Det som skal repeteres i dag, på brettene det hører til | Som over | Som over |

Temaene Flagg, Fylkesvåpen og Kommunevåpen bruker de samme brettene og modusene som Land, Fylker og Kommuner, men spør med et bilde (`Clue::Emblem`). I «Finn på kartet» får du flagget eller våpenet i stedet for navnet. I «Hva heter dette?» får du bildet i stedet for det uthevede området, og kartet viser først hvor det hører hjemme når svaret er gitt. Beste resultat lagres for seg.

Når et svar er gitt, står emblemet ved navnet i alle temaer som har ett.

Fire valg er standard på berøringsskjerm. Fritekst er standard med tastatur.

### Regler

- **Finn på kartet.** Riktig på første forsøk gir full uttelling. Ved feil trykk vises navnet på området du traff, så du lærer noe av bommen. Etter tre feil vises riktig svar, og spørsmålet teller som feil.
- **Hva heter dette?** Kameraet flytter seg til området. De gale alternativene velges blant naboer og enheter i samme gruppe, så de er troverdige.
- **Plasser.** Modusen finnes på brett som spør om steder, som byer, fjell og hovedsteder. Stedene vises ikke på kartet før de er besvart, så det er ingen prikker å velge mellom. Et trykk setter nålen, et nytt trykk flytter den, og «Sett nålen» gir svaret. Avstanden måles langs storsirkelen på kloden. Poengene går fra 100 til 0 og faller med avstanden målt mot utstrekningen til brettet: under en halv prosent av den gir full uttelling, og derfra går poengene ned til en e-del for hver åttende prosent. Minst 50 poeng teller som riktig. Beste resultat er poengsummen. Et brett med flater har ikke modusen, for en flate har ikke ett sted å måle avstanden til, og velges den likevel, spilles brettet som «Finn på kartet».
- **Reise.** Modusen finnes på brettene med stasjonene på én bane, og på kommunene og stedene langs en rute. Stoppene spørres i den rekkefølgen de kommer (`kart-core::journey`). Langs en bane finnes rekkefølgen etter sporet: stasjonene bindes sammen der sporet mellom dem er kortest, og reisen er den lengste veien gjennom det, så stasjoner på en sidelinje er ikke med. Langs en vei er et stopp en kommune der veien går inn i den for første gang, eller et sted ved veien. Antallet spørsmål gir en sammenhengende del av reisen: på en bane et tilfeldig sted og i tilfeldig retning, og på en rute fra der den er planlagt fra. Stoppene foran toget vises ikke. Toget bruker 8 til 14 sekunder på en strekning, og kommer det fram før svaret, vises svaret. De gale alternativene er stopp i nærheten som ikke er passert.
- **Underveis.** Reisen følger posisjonen til enheten i stedet for en klokke, på web og iOS. For spilleren er det en egen modus med eget beste resultat, og i motoren er det `Mode::Journey` med en posisjon (`kart-ui::sheet::Way`). Antallet spørsmål gjelder ikke. Runden begynner når spilleren er under 1,5 km fra banen eller ruten og har flyttet seg 150 meter langs den, så retningen er kjent. Den begynner ved stoppet bak spilleren og går til enden. Spilleren er framme 150 meter før et stopp. Posisjoner som er mindre nøyaktige enn 300 meter, brukes ikke, og på iOS heller ikke de som er eldre enn 15 sekunder (`kart-core::journey::Locator`, `kart-ui::live`). Så lenge appen følger posisjonen, låses ikke skjermen (`App::wants_awake`): på web med Screen Wake Lock, som bes om på nytt når siden synes igjen, og på iOS ved å slå av tidtakeren som låser den.
- **Vanskelighetsgrad.** Hver modus er lett, middels eller vanskelig. Graden gjelder modusen og ikke brettet. «Navngi» er lett, «Plasser» er vanskelig og resten er middels. Skriver spilleren svaret selv, er «Navngi», «Reise» og «Underveis» vanskelige.
- **Fritekst.** Alle offisielle navn godtas, også samiske og kvenske. Store og små bokstaver, bindestrek og mellomrom spiller ingen rolle. Æ, ø og å må skrives riktig, mens andre aksenter er valgfrie. Én skrivefeil i lange navn godtas og vises som «nesten», hvis ikke streng staving er slått på.
- **Små områder.** Enheter som er for små til å treffe, får en ring rundt seg med et trykkfelt på minst 44 punkter. Det gjelder blant annet Vatikanstaten, Monaco og små øykommuner.
- **Treffsjekk.** Et trykk treffer først en ring, så flaten det ligger i, så nærmeste flate innenfor en liten avstand.

### Skisse av grensesnittet til kjernen

```rust
pub enum Action {
    Start(SessionConfig),
    TapMap { at: MapPoint, px_per_unit: f32 },
    Choose(usize),
    SubmitText(String),
    Hint,
    Skip,
    Next,
}

pub enum Effect {
    Feedback(Feedback),
    MoveCamera(CameraTarget),
    Sound(Sound),
    Haptic(Haptic),
    SaveProgress,
    Finished(Summary),
}

impl Session {
    pub fn handle(&mut self, action: Action, now: Timestamp) -> Vec<Effect>;
}
```

### Fremdrift og øving

- **En halvferdig runde kan fortsette.** Appen husker én runde: spørsmålene, svarene, nålene og tiden (`SavedSession` i kjernen og `kart-ui::unfinished`). Forsiden viser den øverst. Den lagres ved hvert svar og hvert gale forsøk, og et uferdig spørsmål stilles på nytt med forsøkene som er brukt. En ny runde tar plassen når det første svaret er gitt. Forekomstene lagres med koden sin, og runden fortsetter bare på utgaven den begynte på. En runde på et veibrett husker også endene av ruten, så ruten kan legges på nytt. En reise som følger den virkelige posisjonen, husker også stoppene i den rekkefølgen de kommer. Når den skal fortsette, finner appen først ut hvor spilleren er nå. Stoppene som ble passert mens appen var lukket, går ut av runden og teller verken som riktige eller gale.
- **Fremdrift lagres per enhet og retning.** Å finne Tsjad på kartet og å kjenne igjen omrisset er to ferdigheter.
- **Øving bruker fem bokser** med økende mellomrom: 1, 3, 7, 21 og 60 dager. Riktig svar på første forsøk flytter enheten opp, alt annet flytter den til start. Den flyttes bare opp når den skulle spørres om, så det samme brettet flere ganger på en dag ikke teller som repetisjon. Er det aller første svaret riktig, begynner enheten i boks to.
- **Svarene lagres når de gis**, for hver modus og ledetråd, også i en runde som avbrytes. «Reise» er ikke med, for den spør om rekkefølgen langs en strekning.
- **Forvekslinger huskes.** Stedet spilleren tok svaret for, er alltid blant alternativene neste gang det øves på.
- **Øvingssiden** deler det som skal repeteres i dag i runder, på brettene som dekker mest. En ferdig runde går rett videre til den neste. Etter en vanlig runde kan spilleren øve på det som ble feil med en gang.
- **En øvingsrunde er ikke et resultat.** Den endrer ikke beste resultat og står ikke blant de sist spilte brettene. Den tar heller ikke plassen til den halvferdige runden, for det som er igjen, står på øvingssiden.
- **Kunnskapskartet** fargelegger hvert område etter hvor godt du kan det. Det bruker samme renderer som spillet.
- **Lagringen er versjonert** og har en migrering per skjemaendring.

## 10. Kartrendering og kamera

### Slik tegnes kartet

Rekkefølgen er hav, omgivelser, flater, terrenglag, elver, veier, indre grenser, kyst og ytre grenser, ringer og nåler. Grensesnittet og etiketter tegnes av egui oppå.

| Del | Teknikk |
| --- | --- |
| Flater | Trekanter i én statisk buffer per detaljnivå. Hvert punkt bærer indeksen til enheten sin. Kantutjevning med MSAA 4×. |
| Farge per enhet | Én liten tekstur med én piksel per enhet. Når et svar gis, skrives noen få piksler, og geometrien røres ikke. |
| Terrenglag | Trekanter i én statisk buffer per kart, tegnet med samme skygger som flatene. Hvert punkt bærer nummeret til laget sitt, og fargen ligger i en tekstur med én piksel per lag. Et lag som er slått av, tegnes ikke. |
| Grenser | Hvert linjestykke er en instans som utvides i skjermrommet. Bredden er lik på alle zoomnivåer, og kanten utjevnes i fragmentskyggeren. |
| Veier | Streker som grensene, i én buffer med klassene som vises. Fargen er dekkende, for linjestykkene overlapper i svingene. Bredden følger roten av målestokken: full på nært hold og ned til 60 % når hele kartet vises, så veiene ikke tar oppmerksomheten fra grensene. |
| Demping rundt brettet | En liten tekstur over hele kartet sier hvor sterkt det tegnes: fullt på brettet og svakere jo lenger unna, og mot kanten av kartet. Den regnes ut fra avstanden til brettet når kartet lastes, og fragmentskyggeren ganger flater, terrenglag, veier og grenser med den. På naturkart regnes avstanden fra alle naturflatene, for landet de ligger i er omgivelser. |
| Gradnettet bak kartet | Lengde- og breddegrader som streker fra egui, regnet ut fra projeksjonen i kartpakken, så de følger kameraet. Avstanden er en toerpotens i grader, så rutene deles i to når kartet zoomes inn, og de nye strekene kommer gradvis. Strekene har tre styrker: annenhver er vanlig, og hver åttende er en hovedstrek med gradtallet langs venstre og nedre kant av kartet. Polarsirklene og vendekretsene er stiplet og har navn. Gradtallene tegnes bare der det er hav. I 2D ligger de under kartet. |
| Krumning | Brettet ligger på en klode som er litt større enn visningen, sett rett ovenfra: avstanden `r` fra midten av visningen blir `R·sin(r/R)`. Kameraet i `kart-core` og hjørneskyggeren regner det samme, så trykk, gradnett og merker treffer kartet. Kloden følger målestokken, så krumningen blir borte når kartet zoomes inn. |
| Relieff i 3D | Et grovt rutenett over hele kartet ligger i én tekstur, og tre finere lag i hver sin, med bare flisene rundt det spilleren ser (`Near` i `kart-core`). En flis som ikke er pakket ut ennå, gir et litt mykere terreng og ikke et hull. Lyset regnes ut til et eget bilde før kartet tegnes (`fs_light`), og bare når kameraet eller høydene er endret: liene mot nordvest lysner og de andre mørkner, fjellene kaster skygger, dalene er mørkere enn ryggene, og toppene får snø. Flatene og terrenglagene leser det samme bildet, så lyset regnes én gang for hver piksel. Skyggene erstatter høydetrinnene, som tones ut. |
| Havet i 3D | Dybdene ligger i én liten tekstur (`Sea` i `kart-core`), med hvor dypt det er, hvordan bunnen heller, og hvor det er land. `fs_sea` farger hele visningen før flatene tegnes, og jevner ut mellom rutene med en kubisk kurve. Så fjernes havet under flatene (`fs_erase`), for ellers skinte det gjennom landet der kartet tones ut. Derfor tegnes et kart med hav alltid til sitt eget mål. Havet har sin egen demping, som når lenger ut enn kartet (`Fade::sea`). På brettene over havene legges formene på bunnen oppå flatene (`fs_seabed`). Gradtallene tegnes da oppå kartet. |
| Hevet kart i 3D | Kartet lener seg bakover når spilleren går nærmere. Det tegnes først på skrå, men flatt, til et bilde som er litt større enn visningen. Bildet legges så over et rutenett med ruter på 2,5 skjermpunkter, der hvert hjørne heves til høyden bakken har på stedet. Da følger grenser, veier og farger med uten egen geometri. `Raised` i `kart-core` regner det samme, så trykk, etiketter, prikker og ruter treffer terrenget. |
| Ringer og nåler | Instanser med avstandsfelt, alltid like store på skjermen. |
| Etiketter | Tekst fra egui, plassert ved etikettpunktet. |

**Detaljnivå.** Rendereren bruker det groveste nivået der forenklingsfeilen er mindre enn én skjermpiksel. Byttet har en liten treghet, så det ikke flimrer rundt grensen.

**Bare det WebGL2 kan.** Ingen beregningsskyggere og ingen lagringsbuffere. Da virker samme renderer i alle nettlesere.

**Tegner bare ved behov.** Appen tegner en ny frame når input kommer eller en animasjon går. Ellers står den stille og bruker ikke strøm.

### Kamera og gester

| Handling | iOS | macOS | Linux | Web |
| --- | --- | --- | --- | --- |
| Panorere | Én finger | Dra, eller to fingre på styreflaten | Dra, eller rulle | Dra eller finger |
| Zoome | Pinch, dobbelttrykk | Pinch, rullehjul, `+` og `-` | Rullehjul, `+` og `-` | Pinch eller rullehjul |
| Velge | Trykk | Klikk | Klikk | Trykk eller klikk |
| Svare | Fire valg | Skriv, eller `1`–`4` | Skriv, eller `1`–`4` | Begge |

- **Treghet og grenser.** Panorering glir ut etter slipp. Kartet kan ikke dras ut av syne, og det fjærer tilbake ved kanten.
- **Animert kamera.** Kameraet flytter seg mykt til et område etter svar og til hele brettet ved start.
- **Tastatur.** Hele spillet kan spilles uten mus: piltaster panorerer, `Enter` bekrefter, `Esc` går tilbake.
- **Pinch på styreflate under Linux mangler** i winit 0.30. Det sjekkes på nytt når winit 0.31 er ute.

egui kjenner igjen selve gestene. Kameramatematikken, tregheten og grensene ligger i `kart-core` og testes uten vindu.

## 11. Brukergrensesnitt

### Skjermer

| Skjerm | Innhold |
| --- | --- |
| Hjem | Temafliser i seksjonene Norge og Verden, og brettene du sist spilte. |
| Tema | Brettene i ett tema. Et trykk på et brett åpner arket med modusene. Vei har valg av rute i stedet for en liste med brett, og rutene som er hentet og lagret. Et tema med ett brett åpner arket rett fra forsiden. |
| Modus | Et ark over siden (`kart-ui::sheet`). Innstillingene som gjelder brettet står øverst: antall spørsmål, svarform, og steder eller kommuner på en rute. Under står ett kort per modus brettet kan spilles i, med forklaring, vanskelighetsgrad og beste resultat. Et trykk på et kort starter runden. Arket glir opp fra kanten nederst mens siden bak blir mørkere, og ned igjen når det lukkes eller runden starter. |
| Spill | Kartet fyller skjermen. Spørsmål øverst, svarvalg nederst, og hvor langt du er kommet i runden i kanten. |
| Resultat | Ingen egen skjerm. Når runden er ferdig, blir kartet stående med svarene på, og kortene viser poeng og tid og knapper for ny runde og start. Kartet kan flyttes og zoomes, og et trykk på en forekomst viser hvordan det gikk med den. I «Plasser» står nålen der den ble satt. |
| Fremdrift | Kunnskapskart og tall per brett. |
| Innstillinger | Kartlag, språk, kartversjon, tema, lyd, haptikk, streng staving og nullstilling. |
| Om | Kilder, lisenser og navngiving. |

### Prinsipper

- **Telefon i høydeformat først.** Skrivebord og nettbrett får samme innhold med kartet større og svarene ved siden av.
- **Egen visuell stil.** egui ser ikke native ut av seg selv. Spillet får designvariabler for farge, avstand, radius og skrift, og egne komponenter for knapp, kort og ark.
- **Trygt område** rundt skjermhakk og hjemmestrek respekteres overalt.
- **Innstillinger står likt overalt.** Navnet står til venstre, og bryteren eller valgene står til høyre.
- **Tilbakemelding uten farge alene.** Riktig og galt vises også med ikon og form, så det virker for fargeblinde.
- **Lyst og mørkt tema** følger systemet.
- **Redusert bevegelse** følger systeminnstillingen.
- **Tekster ligger i oppslagstabeller** for bokmål og engelsk.

## 12. Plattformer

### iOS

- **Bygg.** Rust bygges for `aarch64-apple-ios` og lenkes inn i et lite Xcode-prosjekt som genereres med XcodeGen fra `platforms/ios/project.yml`.
- **120 Hz.** `CADisableMinimumFrameDurationOnPhone` settes i `Info.plist`.
- **Livssyklus.** Tegning stopper når appen går i bakgrunnen, og fremdrift lagres da.
- **Haptikk.** Korte støt ved riktig og galt, gjennom UIKit.
- **Distribusjon.** Appen skal bare til egne enheter og installeres fra Xcode. Uten betalt utviklerkonto må den fornyes hver sjuende dag. TestFlight og App Store er ikke med i planen.

### macOS

- **Bygg.** `cargo run` under utvikling, og en `.app` for utgivelse.
- **Signering og notarisering** trengs bare hvis appen skal deles med andre.

### Linux (Omarchy)

- **Wayland først**, med X11 som reserve.
- **Hyprland.** Appen har en fast app-ID så vindusregler virker, tåler alle vindusstørrelser og følger brøkskalering.
- **Pakking.** En `PKGBUILD` for AUR, en `.desktop`-fil og ikon.
- **Grafikk.** Vulkan gjennom wgpu. OpenGL kan velges med en miljøvariabel hvis driveren lager trøbbel.

### Web

- **Bygg.** `trunk` bygger til statiske filer.
- **Grafikk.** WebGPU når det finnes, ellers WebGL2.
- **Oppstart.** Appen har bare katalogene i seg: navn, nivåer og brett. Kartpakker, terrenglag og emblemer hentes etter at forsiden er framme, og en runde venter på kartet sitt hvis det ikke har kommet. Mens appen selv hentes, tegner nettsiden merket, og åpningen fortsetter derfra.
- **Offline.** En service worker lagrer app, kartpakker og skrift ved første besøk.
- **Lagring.** Fremdrift i nettleserens lager.
- **Publisering.** Hvilken som helst statisk vert.

## 13. Offline og personvern

- **All data ligger i appen.** Kartpakker, skrift og tekster bygges inn. På web hentes de én gang og lagres.
- **Spillet virker uten nett.** Alle brettene, og rutene mellom steder i kartpakken, er i appen. Web-versjonen henter sine egne datafiler fra samme sted som siden, med nettleserens `fetch`.
- **Ruter mellom adresser hentes når spilleren ber om det.** Det er en utvidelse av veimodusen, og det eneste spillet bruker nettet til. Et trykk på «Søk etter adressen på nett» sender teksten i feltet til Kartverket, og et trykk på «Hent ruten» sender start og mål til Statens vegvesen. Ingenting sendes mens spilleren skriver, og siden sier hvem som får hva. Ruten lagres på enheten, så den spilles uten nett etterpå, og hentes ikke en gang til. Spilleren kan fjerne den igjen, og da går resultatene på den også.
- **Appen har ingen nettverksbiblioteker.** `kart-ui` sier hva som skal hentes (`App::take_request`) og leser svaret (`App::answer`), og plattformen henter det. Foreløpig gjør bare web-versjonen det. Der `App::offer_online` ikke er kalt, finnes ikke valget.
- **Hver utgivelse prøves i flymodus** på alle plattformer.
- **Ingenting samles inn.** Fremdrift, innstillinger og lagrede ruter ligger bare på enheten.

## 14. Kvalitet

### Tester

| Lag | Hva som testes | Hvordan |
| --- | --- | --- |
| Kjerne | Regler, poeng, navnesammenligning, utgavevalg, fremdrift | Enhetstester. En hel runde spilles i test. |
| Kjerne | Treffsjekk og kamera | Egenskapstester mot en enkel fasit |
| Kartpakke | Lesing, skriving og eldre formatversjoner | Tur-retur-tester og lagrede eksempelfiler |
| Data | Antall, topologi, navn og identitet | Valideringen i kapittel 7 |
| Renderer | Hvert kart på faste kamerainnstillinger | Tegning uten skjerm, sammenlignet med lagrede bilder |
| Grensesnitt | Flyt fra start til resultat | `egui_kittest` |
| Plattform | Det som ikke kan automatiseres | Sjekkliste per utgivelse på iPhone, Mac og Omarchy |

### Ytelsesmål

Målene justeres etter målingene i Fase 0.

| Mål | Grense |
| --- | --- |
| Frametid under zoom og panorering | Under 8,3 ms på skjermer med 120 Hz, under 16,7 ms ellers |
| Tegning når ingenting skjer | Ingen frames |
| Fra start til brukbar app | Under 1 sekund på iPhone og skrivebord, under 3 sekunder første gang på web |
| Åpne et brett | Under 150 ms |
| Størrelse | Under 40 MB installert på iOS, under 5 MB komprimert WebAssembly |

### CI

| Jobb | Kjører |
| --- | --- |
| Lint | `cargo fmt --check` og `cargo clippy` uten advarsler |
| Test | Alle tester på Linux og macOS |
| Mål | `cargo check` for `wasm32-unknown-unknown` og `aarch64-apple-ios` |
| Avhengigheter | `cargo-deny` for lisenser, sårbarheter og nettverksforbudet |
| Data | Validering av innsjekkede kartpakker |
| Bilder | Bildesammenligning av renderer og grensesnitt |

macOS-kjøring er dyr i private repoer, så den begrenses til det som trenger Metal eller iOS-målet.

## 15. Faser

Anslagene er grove og gjelder én utvikler som styrer agenter.

| Fase | Innhold | Arbeidsdager | Avhenger av |
| --- | --- | --- | --- |
| 0 | Fundament og risikospike | 3–5 | – |
| 1 | Datapipeline og kartpakker | 6–9 | 0 |
| 2 | Spillkjerne | 4–6 | 0 |
| 3 | Kartrenderer og kamera | 5–8 | 0 |
| 4 | Grensesnitt og første spillbare versjon | 6–9 | 1, 2, 3 |
| 5 | iOS-kvalitet og distribusjon | 4–6 | 4 |
| 6 | Fullt innhold og kartversjoner | 5–8 | 4 |
| 7 | Læring og finpuss | 5–7 | 6 |
| 8 | Web | 3–5 | 4 |
| 9 | Landemerker | 5–8 | 6 |
| 10 | Utgivelse og drift | 2–4 | 5, 7 |

Fase 1, 2 og 3 kan gå parallelt i hver sin arbeidskopi. Det forutsetter at typene i kartpakken og en liten håndlaget testpakke lages først, som første oppgave i Fase 1.

### Fase 0: Fundament og risikospike

**Mål:** Bevise at stakken holder på alle fire mål, med ekte data, før noe bygges på den.

- Installer Rust med målene for iOS, iOS-simulator og WebAssembly, en iOS-simulator i Xcode, og `trunk`, `xcodegen`, `cargo-deny` og `just`.
- Lag workspace-et med de fem crate-ene, lint-regler, `justfile`, `CLAUDE.md` med kommandoene, og CI.
- Lag en spike-app i eframe som leser Kartverkets kommunefil rått, triangulerer den og tegner 357 flater med grenser gjennom egui sin wgpu-tilbakeringing. Legg på panorering, zoom, trykk og en måler for frametid.
- Kjør den på Mac, Omarchy, iPhone-simulator, en fysisk iPhone og i Chrome og Safari, også med WebGL2 tvunget. Prøven på Omarchy og på en fysisk iPhone må du gjøre selv.
- Mål frametid under zoom, oppstartstid og størrelser. Prøv pinch, trygt område, 120 Hz, bakgrunn og forgrunn, og skjermtastatur på iPhone.

**Avgjøres her:** eframe direkte på iOS eller egen winit-løkke, og om MSAA 4× holder overalt.

**Ferdig når:**

- Samme kode kjører på alle fire mål.
- Pinch-zoom over minst 300 000 trekanter holder skjermens oppdateringsfrekvens på en fysisk iPhone.
- Appen tegner ingenting når den står i ro.
- Funnene er skrevet inn i ADR 0001, og statusen er satt til vedtatt eller endret.

### Fase 1: Datapipeline og kartpakker

**Mål:** Gjentakbare kartpakker for Norge 2026 og verden 2026.

- Definer typene i kartpakken, leser og skriver, og en håndlaget testpakke.
- Lag kommandoene `fetch`, `build`, `validate`, `preview` og `diff` i `kart-tools`.
- Velg kilde for Norges geometri (vei A eller B) og sett detaljnivåer med ekte målinger.
- Bygg Norge: landmaske, grenseklasser, grupper, navn på norsk, samisk og kvensk, ankerpunkter.
- Bygg verden: landliste etter de redaksjonelle valgene, sju projeksjoner, navn fra CLDR, regioner.
- Lag registeret over enheter og den første endringsloggen.
- Skriv formatet ned i `docs/kartpakke.md`.

**Ferdig når:**

- Ett kommandokall bygger begge pakkene, og to bygg gir like filer.
- Valideringen er grønn.
- Forhåndsvisningene er sett over av et menneske.

### Fase 2: Spillkjerne

**Mål:** Hele spillet kan spilles uten grensesnitt.

- Domenemodellen, katalogen og valg av utgave etter dato.
- Rundens tilstandsmaskin med begge moduser, poeng og oppsummering.
- Treffsjekk med romlig indeks, ringer for små enheter og toleranse.
- Navnesammenligning og valg av gale alternativer.
- Fremdrift, bokser og arv av fremdrift mellom utgaver.
- En tekstbasert spiller i `kart-tools` til utprøving.

**Ferdig når:**

- En hel runde i hver modus spilles i en test.
- Egenskapstestene for treffsjekk og kamera er grønne.
- Kjernen kompilerer til WebAssembly.

### Fase 3: Kartrenderer og kamera

**Mål:** Alle kart tegnes riktig og flytende.

- Flater med farge per enhet, grenser per nivå, ringer, nåler og omgivelser.
- Valg av detaljnivå etter zoom.
- Kamera med treghet, grenser, fjæring og animerte overganger.
- Tegning uten skjerm til bilde, til tester og forhåndsvisning.
- En måler som kjører en fast kamerabevegelse og rapporterer frametid.

**Ferdig når:**

- Bildetestene for alle kart i begge pakkene er grønne.
- Ytelsesmålene i kapittel 14 nås på Mac og iPhone.
- Bytte av detaljnivå ikke synes.

### Fase 4: Grensesnitt og første spillbare versjon

**Mål:** Europa og norske fylker kan spilles i begge moduser.

- Designvariabler, tema og egne komponenter.
- Skjermene hjem, oppsett, spill, resultat og innstillinger.
- Oppsett for telefon i høydeformat og for skrivebord.
- Spilling med bare tastatur.
- Lagring av fremdrift og innstillinger.
- Tekster på bokmål og engelsk.
- Tester av flyten fra start til resultat.

**Ferdig når:**

- Begge brettene kan spilles i begge moduser på Mac, Omarchy og en iPhone med utviklerbygg.
- Fremdriften overlever en omstart.
- Alt virker i flymodus.

### Fase 5: iOS-kvalitet og distribusjon

**Mål:** Appen oppfører seg som en ordentlig iPhone-app.

- Xcode-prosjekt fra XcodeGen, ikon og oppstartsskjerm.
- Rotasjon og iPad.
- Haptikk, og fritekst hvis skjermtastaturet holder.
- Robust livssyklus og måling av strømbruk.
- Ett kommandokall som bygger og installerer på en tilkoblet enhet.

**Ferdig når:**

- Appen kan installeres på egne enheter med ett kommandokall.
- Sjekklisten for enhetstesting er bestått.

### Fase 6: Fullt innhold og kartversjoner

**Mål:** Alt innholdet fra bestillingen, og flere utgaver side om side.

- Alle verdensdelene, hele verden, og brettet der verdensdelene plasseres.
- Regioner som delbrett, for eksempel Vest-Afrika og Karibia.
- Kommuner for hele landet og per fylke, og landsdeler.
- Utgaven for 2020 fra Kartverkets historiske data, og utgaven for 2028 fra oppskrift.
- Valg av kartversjon i innstillingene, skjermen «nytt i kartet» og runden med bare endringene.

**Ferdig når:**

- Brukeren kan bytte mellom 2020, 2026 og 2028.
- Fremdrift for uendrede enheter følger med mellom utgavene.
- Oppskriften for oppdatering i kapittel 7 er fulgt fra start til slutt for 2028.

### Fase 7: Læring og finpuss

**Mål:** Spillet er godt å bruke over tid.

- Øvingsmodus med bokser, og kunnskapskartet.
- Lyd, animasjoner og overganger.
- Fargeblindtrygg palett og redusert bevegelse.
- Gjennomgang av ytelse og strømbruk.
- Tomme tilstander og feilmeldinger.

**Ferdig når:** En ny bruker kan lære seg alle fylkene uten å lese en forklaring, og ytelsesmålene holder fortsatt.

### Fase 8: Web

**Mål:** Samme spill i nettleseren, også uten nett etter første besøk.

- Bygg med `trunk` og inngangspunkt for web.
- Lagring i nettleseren.
- Service worker og manifest.
- Prøving i Safari på iPhone, Chrome og Firefox, også med WebGL2.
- Publisering til en statisk vert.

**Ferdig når:** Spillet kan installeres som app fra nettleseren og virker i flymodus.

### Fase 9: Landemerker

**Mål:** Punkter spilles på samme måte som flater.

- Punkter i pipelinen og i rendereren.
- Modusen der du setter en nål, med poeng etter avstand.
- Modusen der en nål vises og du sier navnet.
- Første pakker: hovedsteder, norske byer og fjelltopper.

**Ferdig når:** Minst ett brett med punkter kan spilles i begge retninger på alle plattformer.

### Fase 10: Utgivelse og drift

**Mål:** En ny versjon kan gis ut med én kommando, og kartet kan oppdateres hvert år.

- Utgivelser fra en tagg: `.app` for macOS, pakke for Linux, arkiv for iOS og publisering av web.
- Versjonsnummer og endringslogg.
- En tørrkjøring av den årlige dataoppdateringen.
- Fast rutine for å løfte egui, wgpu og winit.

**Ferdig når:** Versjon 1.0 er gitt ut på alle plattformene som er valgt.

## 16. Risiko

| Risiko | Konsekvens | Tiltak |
| --- | --- | --- |
| eframe eller winit har svakheter på iOS | Forsinkelse i Fase 0 eller 5 | Prøves først. Tre trinn i reserveplanen med samme grensesnittkode. |
| Norskekysten gir for mye geometri | Treg zoom eller store filer | Tre spaker: toleranse, øyterskel og største zoom. Settes med målinger i Fase 1. |
| Forenkling lager glipper eller overlapp | Stygt kart og gale treff | Forenkling på delt topologi, og validering som stopper bygget. |
| Kystklippingen gir dårlige former | Kartet ligner ikke det folk kjenner | To veier prøves mot hverandre med forhåndsvisninger. |
| WebGL2 mangler noe rendereren bruker | Web virker bare i noen nettlesere | Rendereren holder seg til WebGL2 fra start, og spiken prøver det. |
| NVIDIA og Wayland lager trøbbel med Vulkan | Krasj eller flimmer på Omarchy | Prøves i Fase 0. OpenGL som reserve. |
| egui føles ikke godt nok | Appen virker uferdig | Egen stil tidlig i Fase 4, vurdert på en ekte telefon. |
| Redaksjonelle valg om grenser og navn er omstridte | Feil eller støtende kart | Valgene skrives ned og ligger som data. |
| egui, wgpu og winit endrer seg ofte | Oppgraderinger tar tid | Låste versjoner, og oppgradering som egen oppgave. |
| Omfanget vokser | Første versjon blir aldri ferdig | Fase 4 er en tydelig første leveranse. |

## 17. Avklaringer

Avgjort 2026-12-05:

- Teknologivalget i ADR 0001 er godtatt.
- Repoet ligger åpent på GitHub under `FredricW/kartspill`.
- iOS-appen skal bare til egne enheter.

Disse står åpne. Planen har et forslag til hver, så arbeidet kan starte uten svar.

| Spørsmål | Forslag |
| --- | --- |
| Hvilke land skal det spørres om? | 196, slik kapittel 6 beskriver. |
| Hvilke språk? | Bokmål og engelsk. Samiske og kvenske navn godtas som svar. |
| Hvilke eldre utgaver skal med? | 2020, i tillegg til 2026 og 2028. |
| Hvilken lisens skal koden ha? | Ikke valgt. Repoet er åpent, og uten lisens har andre ikke lov til å bruke koden. |

## 18. Hva som er bekreftet, og hva som ikke er det

### Bekreftet 2026-12-05

| Påstand | Kilde |
| --- | --- |
| GPUI har iOS- og web-backend oppstrøms, men ikke pinch på berøring og ikke transformerbare stier | Kildekoden i `zed-industries/zed` på `36c5ebe` |
| egui 0.38.0 har kode for trygt område på iOS og tar imot pinch, panorering og rå berøring | Kildekoden på taggen `0.38.0` |
| winit 0.30.13 sender pinch bare på macOS og iOS | `src/event.rs` på taggen `v0.30.13` |
| 357 kommuner og 15 fylker i 2026, 356 og 11 i 2020, 422 og 18 i 2018, 19 fylker i 2007 | SSB Klass, klassifikasjon 131 og 104 |
| Endringene 1. januar 2026 | SSB Klass, endringstabellen |
| Endringene 1. januar 2028 | regjeringen.no |
| Kommunefilen: 357 flater, 27 380 linjer, 1 534 055 punkter, EPSG:25833, UTF-8 BOM | Nedlastet og åpnet |
| Kommunefilen inneholder sjøareal | Kartverkets side om grensedata |
| Det kystklippede datasettet er avviklet | Geonorges varsel |
| Lagnavnene i N1000 | Lest ut av FGDB-filen |
| Natural Earth 5.1.2 er siste utgivelse | GitHub-repoet |
| Rust er ikke installert, og Xcode 26.6 har ingen iOS-simulator | Denne Mac-en |

### Ikke bekreftet

- Hvor godt eframe virker på iOS. Kildekoden bygger for iOS, men README nevner ikke plattformen.
- Frametider. Ingenting er målt, fordi Rust ikke er installert.
- Hva lagene i N250 og N1000 inneholder. Bare navnene er sett.
- At de faste nedlastingsadressene finnes for historiske årganger.
- Hvordan mapshaper håndterer datolinjen under projeksjon.
- Hvordan Natural Earth tegner hvert omstridt område.
- Lisensvilkårene for SSB Klass.
- Størrelsen på ferdig app og ferdige kartpakker.

### Kilder

- [zed-industries/zed](https://github.com/zed-industries/zed) og [PR #63068](https://github.com/zed-industries/zed/pull/63068)
- [emilk/egui](https://github.com/emilk/egui) og [rust-windowing/winit](https://github.com/rust-windowing/winit)
- [SSB Klass, kommuneinndeling](https://data.ssb.no/api/klass/v1/classifications/131) og [fylkesinndeling](https://data.ssb.no/api/klass/v1/classifications/104)
- [Kommunesammenslåing og fylkesgrensejustering fra 2028, regjeringen.no](https://www.regjeringen.no/no/tema/kommuner-og-regioner/kommunestruktur/nye-kommunenummer-fra-2028/id3167809/)
- [Grensedata, Kartverket](https://www.kartverket.no/api-og-data/grensedata)
- [Administrative enheter kommuner, Geonorge](https://kartkatalog.geonorge.no/metadata/administrative-enheter-kommuner/041f1e6e-bdbc-4091-b48f-8a5990f3cc5b)
- [Administrative enheter – historiske versjoner, Geonorge](https://kartkatalog.geonorge.no/metadata/administrative-enheter-historiske-versjoner/9bc064e3-6c34-4c3a-8421-00290052e9c0)
- [Varsel om avviklet datasett, Geonorge](https://register.geonorge.no/varsler/norske-fylker-og-kommuner-illustrasjonsdata-2024-klippet-etter-kyst/37dab573-8dcd-46a1-9be6-f43b0a547aac)
- [Natural Earth](https://github.com/nvkelso/natural-earth-vector)

**Natur er flater i en egen pakke.** `norge-natur` har innsjøer, isbreer og øyer som enheter på ett kart og fjordene på et annet, med resten av landet som omgivelser. `Feature::water` sier at en flate er vann, så den tegnes som hav når brettet ikke spør om den. `Board::section` plasserer brettet under Områder, Steder eller Natur på startskjermen. `Board::group` samler brett som er ett av flere like, som kommunene eller fjordene i hvert fylke, under én overskrift på startskjermen. I definisjonen deler `per_parent` et brett etter nivået over og `per_within` etter fylkene i faktaene. Valgene står i `data/datasets/POLICY-norge-natur.md`.

**Havene ligger på et kart over hele verden.** `verden-natur` har ett kart i Equal Earth med 11 grader øst midt på, så klippet ligger i Beringstredet. `Projection::EqualEarth` regner begge veier på ellipsoiden og er sjekket mot PROJ. Enhetene er hav og nivået over er verdenshavene, så brettet «Verdenshavene» er en gruppering av de samme flatene, slik fylkene er av kommunene. Natural Earth deler alt hav i 306 flater, og `tools/pipeline/hav.py` legger hver flate som ikke er en enhet til naboen den har lengst grense mot. Navnene kommer fra Wikidata. En enhet i kilden kan nå ha et eget engelsk navn i `name_en`, og gruppen i `parent_name_en`. Terrenglagene ligger i `verden-natur.kartterreng` og er grovere enn verdensdelenes. Valgene står i `data/datasets/POLICY-verden-natur.md`.

**Bydeler er en egen pakke med ett kart per by.** `norge-bydeler` har bydelene i Oslo, Bergen og Stavanger som enheter, med nabokommunene som omgivelser. Bydelene er for små for kystlinjen i N1000, så flatene er grunnkretser klippet mot N250, og hvert kart har en flatetro projeksjon med sentrum i byen. Terrenglagene er også fra N250 og ligger i `norge-bydeler.kartterreng`. Pakken har ikke kommunene som nivå over, for hver by er sitt eget kart. Oslo har også kartet `oslo-2028` med de åtte bydelene fra bydelsreformen, som et brett ved siden av dagens. Det er en kommende utgave som ligger klar, men i samme pakke, for appen velger ikke utgave etter dato ennå. Ålesund har ingen bydeler, så brettet «Områder i Ålesund» bruker vår egen inndeling av grunnkretsene fra `data/datasets/byomrader.json`. Valgene står i `data/datasets/POLICY-bydeler.md`.

**Svalbard og Jan Mayen er en egen pakke fra Norsk Polarinstitutt.** `svalbard` har øyene som enheter på ett kart og Jan Mayen på et annet, hvert med en flatetro projeksjon, for øyene ligger for langt fra UTM-sone 33. Bjørnøya og Hopen står på sin rette plass. Bosetninger, fjorder, isbreer, fjell, verneområder og landområder er punkter på hvert sitt nivå, valgt etter målestokken Polarinstituttet setter navnet i. Sjøen er ikke en flate i kildene, så fjordene er ikke flater som på fastlandet. Et punkt kan ha et `theme`, et punktnivå kan ha egne skrivemåter i `alt`, og et brett kan stå i en gruppe uten å være delt opp. Terrenglagene har et lag for isbreer. Alle brettene ligger under én flis, «Svalbard». Valgene står i `data/datasets/POLICY-svalbard.md`.

**Kartet vises i 3D, og 2D er et valg.** I 3D får fjellene lys og skygge, og kartet lener seg opp til 45 grader bakover. 2D er kartet slik det var, med høydetrinnene. Spilleren bytter med en knapp på kartet eller i innstillingene, og valget huskes. Kartet lener seg først når halvparten av det er på skjermen, for hele Norge på skrå er vanskelig å lese: Finnmark trykkes sammen, og kysten gror igjen. Vipping gjør små flater mindre, så det skjer gradvis, og brettet legges til rette etter hjørnene sine. På brettene over kommunene i Vestland, Møre og Romsdal og Nordland dekker 17 av 118 kommuner under 10 x 10 skjermpunkter når kartet er flatt, og 31 ved 45 grader. Nesten alt kommer av vinkelen, og ikke av at fjell skjuler noe. Kloden rettes ut mens kartet lener seg, så horisonten aldri kommer inn i visningen. Valgene for høydene står i `data/terrain/POLICY-terreng.md`.

**Delstatene i USA er en egen pakke.** `usa` har de 50 delstatene og Washington D.C. som enheter, med Canada, Mexico og landene rundt som omgivelser. Kilden er Natural Earths lag for delstater og provinser, som har første forvaltningsnivå i alle land, så oppskriften (`delstater` i `tools/pipeline/build.sh`) kan brukes på flere. Alaska og Hawaii ligger på sin riktige plass, i projeksjonen til «US National Atlas», og ikke i rammer ved siden av de 48: da stemmer lengde- og breddegradene, terrenglagene og avstandene nålemodusen måler. Prisen er at de 48 blir små på en telefon før spilleren zoomer. Brettet spør ikke om Washington D.C. Flisen «Delstater i USA» står under «Verden» på forsiden. Valgene står i `data/datasets/POLICY-usa.md`.

**Veimodus regner ruten i appen.** Europa-, riks- og fylkesveiene i N1000 henger sammen i ett nett med bilferjene, så ruter trenger verken nett eller en betalt tjeneste. Veinettet ligger i `MapGeometry::roads`, og `kart_core::route` finner raskeste vei mellom to steder med grove farter per veislag. Appen lager to brett for ruten og legger dem i pakken med `Section::Route`: kommunene veien går gjennom, og stedene nærmere enn 2,5 km fra den. En større by kan ligge opptil 5 km unna, etter folketallet. På brettet med stedene har alle kommunene veien går gjennom farge, også de uten et stopp. Stedene er punktnivået `sted`. Byene og tettstedene på det, og de best kjente av de mindre stedene, har også hvert sitt brett per fylke, under temaet «Byer og steder» (`data/datasets/POLICY-steder.md`). `kart_core::waypoints` velger dem: byene og tettstedene, severdighetene veien går forbi, og mindre steder på lange strekninger uten tettsteder, med de best kjente først. Severdighetene tegnes som ruter på spissen, og på en reise står teksten om dem i sju sekunder før bilen kjører videre av seg selv. Fra og til kan byttes med én knapp. Valgene står i `data/landmarks/POLICY-underveis.md`.

**En rute kan også gå mellom adresser.** Da hentes den fra ruteplantjenesten til Statens vegvesen, som har alle veiene, og adressene fra adresseregisteret til Kartverket. Begge gir svar rett til nettleseren uten nøkkel. Dokumentasjonen til ruteplantjenesten sier likevel at den krever brukernavn, og høyst 2500 spørsmål i døgnet, så det må avklares med Statens vegvesen før mange tar det i bruk. `kart-ui::online` har spørsmålene og svarene. Streken forenkles til 8 meter og lagres i innstillingene i lengde- og breddegrader (`SavedRoute`), rundt 20 kB for en rute på tvers av landet. En lagret rute huskes på et navn laget av endene (`Key::Saved`), og brettene dens heter `vei-egen-…`. En adresse er ikke et sted det kan spørres om, så den tegnes som en firkant på kartet, og reisen begynner ved det første stoppet. På korte turer ligger stoppene tettere enn mellom to byer (`data/landmarks/POLICY-underveis.md`). Kartet viser ikke gatene rundt, bare ruten selv.

**Fakta når svaret er gitt.** Hver forekomst kan ha `Facts` i pakken: folketall, areal, høyde, hovedstad og hvilke fylker den ligger i. `tools/pipeline/fakta.py` skriver dem til en faktafil per datasett, og `kart-tools pack` leser den. Kommunene har folketall og areal fra SSB, landene folketall fra Natural Earth og areal regnet fra kartet, naturflatene areal fra kartet og fylke fra kommuneflatene, og fjellene høyden fra N1000. Fylkene får summen av kommunene. `kart_ui::trivia` setter linjen sammen og legger til det appen kan regne ut selv: plassen på brettet etter høyde eller areal, kommunen og fylket et sted ligger i, og antall kommuner i et fylke. Linjen vises med svaret og blir stående som «Forrige» mens neste spørsmål stilles, så runden ikke stopper opp. Fjordene har ikke areal, fordi flatene er satt sammen av fjordkatalogens deler, og 339 av 565 fjell har ingen høyde i N1000.

**Hendelser er steder med en fortelling.** Brettene under «Hendelser» spør hvor noe skjedde: sport og popkultur, film og TV spilt inn i Norge, og norsk historie. En hendelse er et punkt på nivået `hendelse` i Norge-pakken, med `Facts::story`: spørsmålet, stedet, året, en setning eller to og kilden teksten bygger på. Navnet til forekomsten er en kort tittel som ikke røper stedet. I «Finn» får spilleren spørsmålet og trykker på en av prikkene. I «Navngi» får spilleren en prikk og velger hva som skjedde der. Etter svaret står fortellingen med lenke til kilden, og runden venter på «Neste» i stedet for å gå videre selv. Hendelsene står i `data/events/norge.json` med lengde- og breddegrad, så de kan endres uten GDAL, og `Precision` sier hvor godt punktet treffer. Valgene står i `data/events/POLICY-hendelser.md`.

**Severdigheter er steder med navn og en fortelling.** Temaet «Severdigheter» spør om kjente bygg og naturperler, som Nidarosdomen og Preikestolen: alle sammen, de folk har bygd, og naturen. En severdighet er et punkt på nivået `landemerke` i Norge-pakken, med `Facts::story` som en hendelse, men uten spørsmål (`Story::asks`). Den spørres etter med navnet, og etter svaret står stedet, en setning eller to og kilden. Når en kommune eller by er besvart, nevner faktalinjen severdighetene som ligger der. Severdighetene står i `data/landmarks/norge.json`, og valgene i `data/landmarks/POLICY-severdigheter.md`.
