# Valg i severdighetsbrettene

Severdighetene ligger i `norge.json` i denne mappen. `kart-tools pack` leser filen når den bygger Norge-pakken, og `just data` trengs ikke for å endre dem: kjør bare `cargo run --release -p kart-tools -- pack data/datasets/norge.json assets/packs/norge-2026.kartpack` med `.cache/work` på plass.

## Hva en severdighet er

- **Et kjent sted folk reiser for å se.** Spilleren får navnet og trykker der det ligger, får en prikk og velger navnet, eller setter en nål. Etterpå forteller spillet en setning eller to og lenker til kilden.
- **Severdighetene er en kuratert liste**, ikke alt Kartverket kaller en severdighet. En severdighet skal være kjent over hele landet, og listen skal spre seg over landet, så ikke alt ligger i Oslo og på Vestlandet.
- **`name`** er navnet slik det brukes i dag, høyst 40 tegn, og det vanlige engelske navnet. Der engelsk bruker det norske navnet, står det norske.
- **`place`** er hvor severdigheten ligger, uten å gjenta navnet: kommunen, gjerne med en kjent bygd eller fjord foran, som «Drøbak, Frogn» eller «Lysefjorden, Strand». Kommunen er den fra 2024.
- **`theme`** sier hvilket brett severdigheten hører til: `bygg` for det folk har bygd (kirker, festninger, bruer, veier, fyr, skulpturer og gamle bysentre), og `natur` for fosser, fjell, klipper, breer og strømmer. Alle severdighetene er med i «Kjente severdigheter». Brettene står i `data/datasets/norge.json`.
- En severdighet har ikke spørsmål og år, slik en hendelse har. Den spørres etter med navnet.

## Tekstene og kildene

Reglene er de samme som for hendelsene i `data/events/POLICY-hendelser.md`:

- **Teksten er vår egen**, høyst 220 tegn på hvert språk, og skal ikke være skrevet av fra kilden.
- **Alt i teksten skal stå på siden det lenkes til.**
- **Kildene er helst oppslagsverk og institusjoner**: Store norske leksikon, Riksantikvaren, museene, Nasjonale turistveger og UNESCO. Wikipedia brukes når de andre mangler detaljene.
- **Der historikerne tviler, sier teksten det.**
- **Ingen ulykker og dødsfall.** En klippe eller et fjell er kjent for utsikten, ikke for dem som har falt.

## Hvor nøyaktig stedet er

`at` er lengde- og breddegrad i WGS84, i den rekkefølgen. Punktet kommer fra Wikidata, Kartverkets stedsnavnregister eller OpenStreetMap, og er sjekket mot minst én av de andre. `note` sier hva punktet markerer og hvor det er hentet fra. `precision` betyr det samme som for hendelsene: `exact` er bygget eller formasjonen selv, `near` riktig område innen et par kilometer, som en lang vei eller en gammel bydel, og `rough` et større område.

Severdigheter i samme by ligger minst halvannen kilometer fra hverandre, og Oslo har høyst fire. Ellers blir prikkene liggende oppå hverandre.

## Severdighetene i faktalinjen

Når en kommune eller by er besvart, nevner faktalinjen severdighetene som ligger der (`kart_ui::trivia`). En kommune får dem som ligger i kommuneflaten, og en by dem som ligger i samme kommune og nærmere enn 15 km. Linjen nevner høyst tre ved navn, og sier hvor mange flere det er.
