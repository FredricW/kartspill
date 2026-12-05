# Kartspill

Offline kartspill i Rust for iOS, macOS, Linux og web. Planen står i `docs/PLAN.md`, og teknologivalget i `docs/adr/0001-teknologivalg.md`. Les kapittel 4 og 5 i planen før du endrer arkitektur eller datamodell.

## Kommandoer

- `just spike-data` henter Kartverkets kommunefil og lager testgeometrien appen bygger inn. Må kjøres én gang før `kart-app` kan bygges.
- `just run` starter appen på skrivebordet. `just bench` kjører en fast kamerabevegelse og skriver ut frametider.
- `just render` tegner kartet uten skjerm til `target/norge.png` og måler GPU-tid. Bruk denne til å se resultatet, for en agentøkt har ingen skjerm og vindusmålinger blir ugyldige.
- `just ios-sim` bygger og starter appen i iOS-simulatoren.
- `just web` bygger og serverer web-versjonen med trunk.
- `just check` kjører det samme som CI, pluss byggene for web og iOS.

## Regler

- `kart-core` gjør ingen I/O og bruker verken klokke, wgpu, egui eller `unsafe`. Tid og tilfeldighet sendes inn.
- `kart-render` kjenner ikke egui eller winit, og bruker bare det WebGL2 har: ingen lagringsbuffere og ingen beregningsskyggere.
- wgpu-versjonen følger egui-wgpu. Løft dem sammen.
- Be bare om wgpu-grensene rendereren trenger. iOS-simulatoren avviser standardgrensene.
- egui, eframe og wgpu endrer API ofte. Les kilden i `~/.cargo/registry/src` før du skriver mot dem.
- Dokumentasjon og kommentarer er på bokmål. Navn i koden og commit-meldinger er på engelsk.
