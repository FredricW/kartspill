# Kartspill

Offline kartspill i Rust for iOS, macOS, Linux og web. Planen står i `docs/PLAN.md`, og teknologivalget i `docs/adr/0001-teknologivalg.md`. Les kapittel 4 og 5 i planen før du endrer arkitektur eller datamodell.

## Kommandoer

- `just run` starter spillet på skrivebordet, `just ios-sim` i iOS-simulatoren og `just web` i nettleseren.
- `just check` kjører det samme som CI, pluss byggene for web og iOS.
- Vercel bygger web-versjonen med `platforms/web/vercel-build.sh` ved hver push: `main` går til <https://kartspill.vercel.app>, andre grener får en forhåndsvisning. Tjenestearbeideren (`platforms/web/sw.js`) er slått av på localhost.
- `just preview norge-2026 fylker` tegner et brett uten skjerm til `target/preview.png` og måler GPU-tid. Bruk denne til å se kartet, for en agentøkt har ingen skjerm og vindusmålinger blir ugyldige. Web-versjonen kan prøvespilles i en nettleser.
- `just preview norge-2026 fylker target/preview.png --theme dark --layers elevation,forest` tegner brettet med spillets farger og terrenglag. `--zoom 4 --at 0.2,0.8` går nærmere et sted på brettet.
- `just screen target/screen.png --tap 287,170` tegner en skjerm i spillet til bilde. Uten trykk viser bildet forsiden. Hvert `--tap x,y` og `--scroll punkter` spilles av i rekkefølge, så alle skjermene kan nås. Bruk denne til å se grensesnittet etter en endring.
- `just data-fetch` og `just data` henter kildene og bygger kartpakkene i `assets/packs` og terrenglagene i `assets/terrain` på nytt. Det krever GDAL og mapshaper og trengs bare når kartdata endres. Pakkene og terrenglagene er sjekket inn.

## Slik henger det sammen

- `tools/pipeline/build.sh` gjør kildene om til TopoJSON med mapshaper. `kart-tools pack` leser den og en definisjon i `data/datasets`, runder av hjørnene, triangulerer, validerer og skriver kartpakken.
- `rounding` i definisjonen er den største radien hjørnene i grenser, kyst og veier rundes av med, i kartets enhet. Et kart kan ha sin egen. Uten `rounding` står linjene som mapshaper skrev dem.
- Terrenglagene (høyde, skog og tettbebyggelse) ligger i egne filer, så alle kart over samme område deler dem. `build.sh terreng` lager flatene og klipper dem mot landet i `<kart>-rundet.topojson`, som `kart-tools pack` skriver, så pakkene bygges først. `kart-tools terrain` leser flatene og en definisjon i `data/terrain`. Et kart finner lagene sine på navnet `datasett/kart`. Valgene står i `data/terrain/POLICY-terreng.md`.
- `kart-core` har formatene (`pack` og `terrain`), kartet i minnet (`map`), spillmotoren (`game`), navnesammenligning (`names`) og kameraet.
- `kart-render` tegner et `LoadedMap`. `kart-ui` har skjermene, og `kart-app` er eframe-skallet.

## Regler

- `kart-core` gjør ingen I/O og bruker verken klokke, wgpu, egui eller `unsafe`. Tid og tilfeldighet sendes inn.
- `kart-render` kjenner ikke egui eller winit, og bruker bare det WebGL2 har: ingen lagringsbuffere og ingen beregningsskyggere.
- wgpu-versjonen følger egui-wgpu. Løft dem sammen.
- Be bare om wgpu-grensene rendereren trenger. iOS-simulatoren avviser standardgrensene.
- egui, eframe og wgpu endrer API ofte. Les kilden i `~/.cargo/registry/src` før du skriver mot dem.
- Dokumentasjon og kommentarer er på bokmål. Navn i koden og commit-meldinger er på engelsk.
