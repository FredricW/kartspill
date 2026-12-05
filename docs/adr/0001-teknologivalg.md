# ADR 0001: Teknologivalg

- **Status:** Vedtatt 2026-12-05. Fase 0 kan fortsatt endre den, se «Når beslutningen vurderes på nytt».
- **Dato:** 2026-12-05
- **Gjelder:** språk, rendering, UI-rammeverk og plattformskall

## Bakgrunn

Spillet skal tegnes med vektor, kjøre på iOS, macOS og Linux (Omarchy, altså Arch med Hyprland på Wayland), ha høy ytelse, føles native og virke uten nett. Web skal være mulig senere. Bestillingen foreslo «kanskje Rust GPUI».

Kartlerretet er produktet. Brukeren panorerer, zoomer og trykker på ett stort vektorkart, mens menyer, knapper og tekst utgjør en liten del. Rammeverkene er derfor vurdert først og fremst på hvor godt de tegner og styrer et slikt lerret på en telefon.

## Beslutning

1. **Rust** i ett workspace, med en kjerne som ikke gjør I/O og ikke kjenner plattformen.
2. **Egen kartrenderer på wgpu.** Geometrien trianguleres når kartpakken bygges, og ligger i statiske GPU-buffere. Zoom og panorering endrer én transformasjon. Fargen til hvert område hentes fra en liten tekstur som oppdateres når spilltilstanden endrer seg.
3. **egui med eframe** til grensesnitt, vindu, input og web-skall. Kartet tegnes inn i eguis renderpass gjennom `egui_wgpu::CallbackTrait`.
4. **GPUI brukes ikke nå.** Kjernen og rendereren kjenner ikke UI-rammeverket, så skallet kan byttes senere uten å røre dem.

## Hvorfor ikke GPUI nå

GPUI fikk støtte for web og iOS i løpet av 2026. `gpui_web` har ligget i Zed-repoet minst siden mars, og `gpui_ios` ble slått sammen 14. oktober 2026 ([PR #63068](https://github.com/zed-industries/zed/pull/63068)). Alle fire målplattformene finnes altså oppstrøms. Tre forhold gjør likevel GPUI til feil valg for dette spillet akkurat nå. Alle er lest ut av kildekoden i `zed-industries/zed` på commit `36c5ebe` (2026-12-05).

1. **Pinch-zoom finnes ikke på berøringsskjerm.** `crates/gpui/src/gestures.rs` sier: «Pinch recognition is not implemented yet, and additional touches are ignored while one is being recognized.» `PinchEvent` sendes bare fra macOS- og Linux-backendene, altså fra styreflater. Rå berøringshendelser går rett til GPUIs egen gjenkjenner og når aldri elementene (`TouchEvent` kan ikke brukes med `Window::on_mouse_event`), så vi kan ikke lage gjenkjenningen selv uten å endre GPUI.
2. **Stier bygges og sorteres på CPU i hver frame.** En `Path` lagrer kurvene i vinduspiksler og kan ikke transformeres når den males. `Window::paint_path` kaller `PaintedPath::new`, som fordeler kurvene på fliser (`path_winding::bin`) hver gang. Under zoom må derfor alle synlige omriss bygges og sorteres på nytt i hver frame. Grenselinjer må i tillegg utvides til flater på CPU. GPUI har ingen måte å tegne egen GPU-geometri på.
3. **Ingen utgivelse inneholder iOS og web.** `gpui` på crates.io er versjon 0.2.2 fra oktober 2025. iOS- og web-backendene får man bare som git-avhengighet til Zed-monorepoet, eller gjennom de ukentlige øyeblikksbildene `gpui-pre*`, som publiseres av vedlikeholderen av gpui-component og ikke av Zed. iOS-backenden er sju uker gammel.

GPUI ville gitt bedre tekst og en mer ferdig UI-følelse: CoreText, innebygd tekstinput på iOS og rulling med riktig fysikk. Det veier ikke opp for punkt 1 og 2 når kartet er hovedsaken.

Jeg har ikke målt hvor mye punkt 2 koster i praksis, fordi Rust ikke er installert på maskinen. Konklusjonen bygger på hva koden gjør, ikke på et målt tall.

## Hvorfor egui og eframe med egen wgpu-renderer

Dette er lest ut av kildekoden til egui 0.38.0 (2026-12-01) og winit 0.30.13:

- **Gester er dekket på alle mål.** `egui-winit` tar imot rå berøring, `PinchGesture`, `PanGesture` og `RotationGesture`. egui regner selv ut zoom og forflytning fra to fingre (`MultiTouchInfo`), så samme kode gir pinch-zoom på iOS, på web og på berøringsskjermer under Wayland. På macOS kommer styreflatens pinch fra winit.
- **iOS har det nødvendige.** winit har gjenkjennere for pinch, panorering, rotasjon og dobbelttrykk i UIKit, viser skjermtastaturet gjennom `set_ime_allowed`, og rapporterer trygt område. `egui-winit` har egen kode for trygt område på iOS (`safe_area.rs`).
- **Web er førsteklasses.** eframe kjører på WebGPU når det finnes, og WebGL2 ellers.
- **Grensesnittet kan testes uten skjerm.** `egui_kittest` driver grensesnittet gjennom AccessKit og sammenligner skjermbilder.
- **Kartet får full GPU-ytelse.** Rendereren bruker bare det WebGL2 også har: vanlige vertex- og indeksbuffere, instansiering og én liten tekstur. Kostnaden ved zoom er uavhengig av antall polygoner på CPU-siden.

Én ting er ikke bekreftet: eframes README nevner Linux, macOS, Windows, Android og web, men ikke iOS. Kildekoden har egne iOS-grener, så det bygger, men hvor godt det virker må prøves. Det er første oppgave i Fase 0.

## Reserveplan for iOS

egui trenger bare inputhendelser og en wgpu-flate. Hvis eframe ikke holder på iOS, finnes det to trinn til, og grensesnittkoden er den samme i alle tre:

1. eframe direkte (førstevalg).
2. Egen winit-løkke med `egui-winit` og `egui-wgpu`.
3. Et lite UIKit-skall i Swift som eier en Metal-flate og sender berøring videre til Rust.

## Alternativer som ble vurdert

| Alternativ | Vurdering |
| --- | --- |
| **GPUI** | Se over. Vurderes på nytt når vilkårene nederst er oppfylt. |
| **Bevy 0.20** | En hel spillmotor. Dekker plattformene, men vi trenger verken ECS, ressurssystem eller 3D. Koster størrelse, særlig på web, og API-et brytes ofte: 0.19 kom 19. juni og 0.20 8. oktober 2026. Bruker samme winit som eframe, så den løser ingen iOS-risiko. |
| **Slint** | Deklarativt UI med wgpu-integrasjon. Ikke undersøkt i dybden. Lisensmodellen (GPLv3, gratislisens med vilkår eller kommersiell) og koblingen til bestemte wgpu-versjoner gjør den mindre fri enn egui. |
| **Makepad** | Sikter mot de samme plattformene, men `makepad-widgets` på crates.io er sist oppdatert i mai 2025, og dokumentasjonen er tynn. |
| **Flutter** | Ville trolig møtt plattformkravene med minst risiko. Det er Dart og ikke Rust, og kartrendereren måtte skrives der. |
| **Tauri eller annen webview** | Ytelse og følelse avhenger av systemets webview. WebKitGTK på Linux er det svake leddet, og det strider mot målet om å føles native. |
| **SwiftUI med Rust-kjerne** | Best følelse på Apple-plattformene, men gir ikke Linux. |

## Konsekvenser

**Fordeler**

- Zoom og panorering koster det samme med 50 og 500 000 trekanter på skjermen.
- Én inputmodell på alle plattformer.
- Web faller ut av de samme valgene. Ingen del av rendereren krever WebGPU.
- Kjernen kan testes fullt ut uten GPU og uten vindu.

**Ulemper og tiltak**

- **iOS er ikke en offisielt nevnt eframe-plattform.** Prøves i Fase 0. Reserveplanen står over.
- **egui ser ikke native ut av seg selv.** Spillet får et eget uttrykk med designvariabler og egne komponenter. Det er vanlig for spill, men det er arbeid, og det er lagt inn i Fase 4.
- **Styreflate-pinch på Linux mangler.** winit 0.30 sender `PinchGesture` bare på macOS og iOS. På Linux zoomer man med rullehjul, to-fingers rulling og tastatur.
- **wgpu-versjonen følger egui.** egui 0.38 bruker wgpu 30, mens nyeste wgpu er 31. Versjonen settes ett sted i workspace-et.
- **Tekstfeltet er eguis eget.** Skrivemodus på iOS avhenger av winits enkle tastaturstøtte. Flervalg er derfor standard på berøringsskjerm.

## Når beslutningen vurderes på nytt

- Fase 0 når ikke kravene sine (se planen).
- GPUI får alle disse tre: pinch-gjenkjenning for berøring, stier som kan transformeres uten å bygges på nytt eller en måte å tegne egen GPU-geometri på, og en publisert utgivelse som inneholder iOS og web.

## Funn fra Fase 0

Målt 2026-12-05 med Kartverkets rå kommunefil: 997 043 trekanter og 508 537 grenselinjestykker.

| Mål | Resultat |
| --- | --- |
| iOS-simulator (iPhone 17 Pro, iOS 26.5) | eframe starter direkte, uten egen winit-løkke. Trygt område virker. 479 frames på 8 sekunder med median 16,7 ms. Simulatoren er låst til 60 Hz. |
| Web (Chromium, WebGPU, 2560×1600) | 961 frames på 8 sekunder med median 8,3 ms og verste frame 10,9 ms. |
| GPU-tid uten skjerm (M3 Max, 1179×2556, MSAA 4×) | Median 1,5 ms per frame, hvorav flatene er 0,7 ms. Opplasting av geometrien tar 50 ms. |
| I ro | Appen tegner ikke når ingenting endrer seg. |

Det vi lærte:

- **eframe holder på iOS så langt.** Reserveplanen trengs ikke for å starte. Pinch, 120 Hz og skjermtastatur må prøves på en fysisk iPhone.
- **iOS-simulatoren avviser wgpus standardgrenser.** Appen ber derfor bare om grensene for WebGL2, tilpasset adapteren.
- **eframe på web har ingen MSAA.** Rendereren må tegne til sitt eget flerpunktsmål der.
- **Vindusmålinger er ugyldige uten skjerm.** `kart-tools spike-render` tegner til bilde og måler GPU-tid i stedet.

Ikke prøvd ennå: fysisk iPhone, Omarchy, Safari og tvungen WebGL2.

## Kilder

Alt er hentet 2026-12-05.

- [zed-industries/zed](https://github.com/zed-industries/zed) på commit `36c5ebe`: `crates/gpui/src/gestures.rs`, `path_builder.rs`, `path_winding.rs`, `scene.rs`, `window.rs`, og katalogene `crates/gpui_ios` og `crates/gpui_web`
- [PR #63068, gpui_ios: Add iOS platform backend](https://github.com/zed-industries/zed/pull/63068)
- crates.io: `gpui` 0.2.2 (2025-10-22), `gpui-pre` 0.3.15 (2026-11-30), `egui` og `eframe` 0.38.0, `winit` 0.30.13, `wgpu` 31.0.1, `bevy` 0.20.1, `makepad-widgets` 1.0.0 (2025-05-13)
- [emilk/egui](https://github.com/emilk/egui) på taggen `0.38.0`: `crates/egui-winit/src/lib.rs`, `crates/egui-winit/src/safe_area.rs`, `crates/eframe/README.md`
- [rust-windowing/winit](https://github.com/rust-windowing/winit) på taggen `v0.30.13`: `src/event.rs`, `src/platform_impl/ios/`
- [Bevy 0.19](https://bevy.org/news/bevy-0-19/) og [Bevy 0.20](https://bevy.org/news/bevy-0-20/)
