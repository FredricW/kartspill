# Kartspill

Offline kartspill i Rust for iOS, macOS, Linux og web. Planen står i `docs/PLAN.md`, og teknologivalget i `docs/adr/0001-teknologivalg.md`. Les kapittel 4 og 5 i planen før du endrer arkitektur eller datamodell.

## Kommandoer

- `just run` starter spillet på skrivebordet, `just ios-sim` i iOS-simulatoren og `just web` i nettleseren.
- `just check` kjører det samme som CI, pluss byggene for web og iOS.
- Vercel bygger web-versjonen med `platforms/web/vercel-build.sh` ved hver push: `main` går til <https://kartspill.vercel.app>, andre grener får en forhåndsvisning. Tjenestearbeideren (`platforms/web/sw.js`) er slått av på localhost.
- `just preview norge-2026 fylker` tegner et brett uten skjerm til `target/preview.png` og måler GPU-tid. Bruk denne til å se kartet, for en agentøkt har ingen skjerm og vindusmålinger blir ugyldige. Web-versjonen kan prøvespilles i en nettleser.
- `just data-fetch` og `just data` henter kildene og bygger kartpakkene i `assets/packs` på nytt. Det krever GDAL og mapshaper og trengs bare når kartdata endres. Pakkene er sjekket inn.

## Slik henger det sammen

- `tools/pipeline/build.sh` gjør kildene om til TopoJSON med mapshaper. `kart-tools pack` leser den og en definisjon i `data/datasets`, triangulerer, validerer og skriver kartpakken.
- `kart-core` har formatet (`pack`), kartet i minnet (`map`), spillmotoren (`game`), navnesammenligning (`names`) og kameraet.
- `kart-render` tegner et `LoadedMap`. `kart-ui` har skjermene, og `kart-app` er eframe-skallet.

## Regler

- `kart-core` gjør ingen I/O og bruker verken klokke, wgpu, egui eller `unsafe`. Tid og tilfeldighet sendes inn.
- `kart-render` kjenner ikke egui eller winit, og bruker bare det WebGL2 har: ingen lagringsbuffere og ingen beregningsskyggere.
- wgpu-versjonen følger egui-wgpu. Løft dem sammen.
- Be bare om wgpu-grensene rendereren trenger. iOS-simulatoren avviser standardgrensene.
- egui, eframe og wgpu endrer API ofte. Les kilden i `~/.cargo/registry/src` før du skriver mot dem.
- Dokumentasjon og kommentarer er på bokmål. Navn i koden og commit-meldinger er på engelsk.
