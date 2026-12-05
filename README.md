# Kartspill

Et kartspill med to retninger: du får et navn og skal finne stedet på kartet, eller du får et sted og skal si hva det heter. Kartet tegnes med vektor, spillet virker uten nett, og det skal kjøre på iOS, macOS og Linux. Web er et senere mål.

«Kartspill» er et arbeidsnavn.

## Status

Planlegging. Repoet inneholder foreløpig bare planen og beslutningsgrunnlaget, ingen kode.

| Dokument | Innhold |
| --- | --- |
| [docs/PLAN.md](docs/PLAN.md) | Plan for full implementasjon: arkitektur, datamodell, kartversjoner, faser og risiko |
| [docs/adr/0001-teknologivalg.md](docs/adr/0001-teknologivalg.md) | Hvorfor Rust med egen wgpu-renderer og egui, og hvorfor ikke GPUI nå |

## Første innhold

- **Verden:** ett kart per verdensdel, der du plasserer landene.
- **Norge:** fylker og kommuner, for hele landet eller ett fylke om gangen.
- **Kartversjoner:** hver inndeling har en gyldighetsdato, så 2020-, 2026- og 2028-inndelingen kan ligge side om side.
- **Senere:** landemerker som punkter, etter samme mønster.

## Før første kodelinje

Denne Mac-en mangler det Fase 0 trenger:

- Rust er ikke installert (`rustup`, med målene `aarch64-apple-ios`, `aarch64-apple-ios-sim` og `wasm32-unknown-unknown`).
- Xcode 26.6 er installert, men uten iOS-simulator.

Resten av verktøyene står i [planen](docs/PLAN.md#fase-0-fundament-og-risikospike).

## Datakilder

Kartdata kommer fra Kartverket (CC BY 4.0), SSB og Natural Earth. Kilder, lisenser og navngivingskrav står i [planen](docs/PLAN.md#6-datakilder-og-lisenser).
