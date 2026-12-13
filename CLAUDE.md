# Stedsans

Offline kartspill i Rust for iOS, macOS, Linux og web. Planen står i `docs/PLAN.md`, og teknologivalget i `docs/adr/0001-teknologivalg.md`. Les kapittel 4 og 5 i planen før du endrer arkitektur eller datamodell.

## Kommandoer

- `just run` starter spillet på skrivebordet, `just ios-sim` i iOS-simulatoren og `just web` i nettleseren.
- `just check` kjører det samme som CI, pluss byggene for web og iOS.
- Vercel bygger web-versjonen med `platforms/web/vercel-build.sh` ved hver push: `main` går til <https://kartspill.vercel.app>, andre grener får en forhåndsvisning. Tjenestearbeideren (`platforms/web/sw.js`) er slått av på localhost.
- `just preview norge-2026 fylker` tegner et brett uten skjerm til `target/preview.png` og måler GPU-tid. Bruk denne til å se kartet, for en agentøkt har ingen skjerm og vindusmålinger blir ugyldige. Web-versjonen kan prøvespilles i en nettleser.
- `just preview norge-2026 fylker target/preview.png --theme dark --layers elevation,forest,roads` tegner brettet med spillets farger og terrenglag. `roads` gir hovedveiene, `all-roads` alle veiene og `rails` jernbanen. `--zoom 4 --at 0.2,0.8` går nærmere et sted på brettet. `--globe on` krummer brettet som kloden i spillet gjør, omtrent like mye.
- `just screen target/screen.png --tap 287,170` tegner en skjerm i spillet til bilde. Uten trykk viser bildet forsiden. Hvert `--tap x,y`, `--drag x1,y1,x2,y2` og `--scroll punkter` spilles av i rekkefølge, så alle skjermene kan nås. Et drag er en finger som drar og slipper i fart. Bruk denne til å se grensesnittet etter en endring.
- Bildet tas når skjermen har falt til ro. `--settle 0 --tap 195,800 --wait 0.5` tar det et halvt sekund etter trykket, midt i en bevegelse, og `--film 2` lager en film av de neste to sekundene i stedet for ett bilde. Filmen er en PNG som går i sløyfe. Bruk `--scale 1` så den ikke blir for stor.
- `just icons` tegner ikonet til appen, merket fra forsiden, til bildefilene i `platforms/web`. Det trengs bare når merket eller fargene endres.
- `just emblems` henter flagg og våpen fra Wikimedia Commons og bygger emblemfilene i `assets/emblems`. Alle bildene tegnes til `target/emblemer-verden.png` og `target/emblemer-norge.png`, så de kan ses over. Det trengs bare når en enhet får nytt flagg eller våpen, eller registeret får nye enheter.
- `just data-fetch` og `just data` henter kildene og bygger kartpakkene i `assets/packs` og terrenglagene i `assets/terrain` på nytt. Det krever GDAL og mapshaper og trengs bare når kartdata endres. Pakkene og terrenglagene er sjekket inn.

## Slik henger det sammen

- `tools/pipeline/build.sh` gjør kildene om til TopoJSON med mapshaper. `kart-tools pack` leser den og en definisjon i `data/datasets`, triangulerer, validerer og skriver kartpakken. `kart-tools::mesh` rydder i trekantene etterpå, for lange og flate trekanter vrenges når kartet krummer og gir streker i halvgjennomsiktige flater.
- Terrenglagene (høyde, skog, tettbebyggelse, veier og jernbane) ligger i egne filer, så alle kart over samme område deler dem. `build.sh terreng` lager flatene og strekene, og `kart-tools terrain` leser dem og en definisjon i `data/terrain`. Et kart finner lagene sine på navnet `datasett/kart`. Veiene har to klasser, og innstillingene velger mellom ingen, hovedveiene og alle. Jernbanen er en tredje klasse med sin egen bryter. Veinettet til veimodusen er noe annet og ligger i kartpakken. Valgene står i `data/terrain/POLICY-terreng.md`.
- Flagg og våpen ligger også i egne filer, for et våpen følger enheten og ikke utgaven. `tools/pipeline/emblemer.py` finner bildet til hver kode i Wikidata, og `kart-tools emblems` leser bildene og en definisjon i `data/emblems`. Et bilde hører til en enhet i registeret. Valgene står i `data/emblems/POLICY-emblemer.md`.
- Bydelene i Oslo, Bergen og Stavanger er en egen pakke, `norge-bydeler`, med ett kart per by. `build.sh bydeler` slår Kartverkets grunnkretser sammen etter SSBs bydelsinndeling og klipper dem mot sjøen i N250, for N1000 er for grovt til et kart over én by. Hvert kart har sin egen projeksjon med sentrum i byen, og egne terrenglag fra N250 (`build.sh terreng-bydeler`). Oslo har to kart av de samme grunnkretsene: `oslo` med dagens bydeler og `oslo-2028` med de åtte byen får i 2028, etter koblingstabellen fra Oslo kommune. Valgene står i `data/datasets/POLICY-bydeler.md`.
- Jernbanestasjonene er steder i Norge-pakken, på nivået `stasjon`. `build.sh baner` henter sporene og stasjonene fra Bane NORs banenettverk, og `tools/pipeline/baner.py` beholder stasjonene togene stopper på etter rutedataene til Entur. Banene tegnes som terrenglag, og et brett som spør om stasjoner viser dem uansett hva innstillingene sier (`Layers::on_board`). Banene en stasjon ligger på står i `Facts::within` og gir et brett per bane. Valgene står i `data/datasets/POLICY-baner.md`.
- Hendelsene («Hvor brakk Oddvar Brå staven?») er steder i Norge-pakken med et spørsmål, en kort fortelling og en kilde. De står i `data/events/norge.json` med lengde- og breddegrad, og `kart-tools pack` leser dem direkte. Valgene står i `data/events/POLICY-hendelser.md`.
- `kart-core` har formatene (`pack`, `terrain` og `emblem`), kartet i minnet (`map`), spillmotoren (`game`), navnesammenligning (`names`) og kameraet.
- På skrivebord og iOS er datafilene bygd inn hele. På web bygger `crates/kart-app/build.rs` bare inn katalogene (`Pack::catalog` og tilsvarende for terreng og emblemer: filene uten geometri og bilder), som er nok til menyene. Resten hentes fra `assets/` når appen har startet (`crates/kart-app/src/web.rs`) og gis til `App::deliver`. En runde som begynner før kartet har kommet, venter på `Screen::Fetching`. Tjenestearbeideren lagrer filene, så spillet virker uten nett etter første besøk.
- Mens web-versjonen hentes, tegner `platforms/web/index.html` merket i JavaScript, og åpningen tar over der det slapp (`Opening::carried`). Tegningen står to steder, og testen `the_loading_page_draws_the_same_mark` i `kart-ui::brand` passer på at tallene er like.
- `kart-render` tegner et `LoadedMap`. `kart-ui` har skjermene, og `kart-app` er eframe-skallet.
- Bevegelsene ligger sju steder. `kart-ui::motion` har hvordan en side kommer fram og går ut, `kart-ui::brand` har merket og åpningen, og `MapRenderer::set_gathering` samler kartet av brikker når en runde begynner og løser det opp når den er over. `kart-ui::marks` har det som skjer på kartet når spilleren svarer: ringen fra et trykk, prikker som spretter og rister, og strekene som vandrer rundt forekomsten som er uthevet. `kart-ui::flood` lar en flate bytte farge fra trykket og utover. Når runden er ferdig, går en lysning over hele brettet som et bånd fra midten og utover (`MapRenderer::set_glint`), og prikkene spretter når den når dem. `kart-ui::glide` lar kartet gli videre når en finger eller mus slipper det i fart. En styreflate på macOS gir den glidningen selv. Rendereren tegner fargeendringene og strekene med `set_color_change`, `set_floods` og `set_outline`, og `kart-core::outline` finner ringene rundt en flate. Klokkene telles opp bilde for bilde, så `just screen` kan stoppe dem hvor som helst.

## Regler

- `kart-core` gjør ingen I/O og bruker verken klokke, wgpu, egui eller `unsafe`. Tid og tilfeldighet sendes inn.
- `kart-render` kjenner ikke egui eller winit, og bruker bare det WebGL2 har: ingen lagringsbuffere og ingen beregningsskyggere.
- wgpu-versjonen følger egui-wgpu. Løft dem sammen.
- Be bare om wgpu-grensene rendereren trenger. iOS-simulatoren avviser standardgrensene.
- egui, eframe og wgpu endrer API ofte. Les kilden i `~/.cargo/registry/src` før du skriver mot dem.
- Dokumentasjon og kommentarer er på bokmål. Navn i koden og commit-meldinger er på engelsk.
