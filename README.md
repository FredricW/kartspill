# Stedsans

Et kartspill med to retninger: du får et navn og skal finne stedet på kartet, eller du får et sted og skal si hva det heter. Kartet tegnes med vektor, spillet virker uten nett, og det skal kjøre på iOS, macOS, Linux og i nettleseren.

## Status

En første spillbar versjon. Europa (46 land), norske fylker og kommuner kan spilles i begge retninger på macOS, i iOS-simulatoren og i nettleseren. Det er ikke prøvd på en fysisk iPhone eller på Linux ennå.

```sh
just run       # skrivebord
just ios-sim   # iOS-simulator
just web       # nettleser
```

Web-versjonen ligger på <https://kartspill.vercel.app>. Den bygges av Vercel ved hver push til `main`, kan legges på hjemskjermen og starter uten nett etter første besøk.

Du trenger Rust (versjonen i `rust-toolchain.toml`) og `just`. Web krever i tillegg `trunk`.

| Dokument | Innhold |
| --- | --- |
| [docs/PLAN.md](docs/PLAN.md) | Plan for full implementasjon: arkitektur, datamodell, kartversjoner, faser og risiko |
| [docs/adr/0001-teknologivalg.md](docs/adr/0001-teknologivalg.md) | Hvorfor Rust med egen wgpu-renderer og egui, og hvorfor ikke GPUI nå |

## Første innhold

- **Verden:** ett kart per verdensdel, der du plasserer landene.
- **Norge:** fylker og kommuner, for hele landet eller ett fylke om gangen.
- **Kartversjoner:** hver inndeling har en gyldighetsdato, så 2020-, 2026- og 2028-inndelingen kan ligge side om side.
- **Senere:** landemerker som punkter, etter samme mønster.

## Datakilder

Kartdata kommer fra Kartverket (CC BY 4.0), Norsk Polarinstitutt (CC BY 4.0), SSB, Natural Earth, NOAA (høydemodellen ETOPO 2022), Bane NOR og Entur (jernbanen og stasjonene, NLOD), NVE (elvene, kraftverkene og kraftnettet, NLOD). Kilder, lisenser og navngivingskrav står i [planen](docs/PLAN.md#6-datakilder-og-lisenser).
