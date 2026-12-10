# Valg i hendelsesbrettene

Hendelsene ligger i `norge.json` i denne mappen. `kart-tools pack` leser filen når den bygger Norge-pakken, og `just data` trengs ikke for å endre dem: kjør bare `cargo run --release -p kart-tools -- pack data/datasets/norge.json assets/packs/norge-2026.kartpack` med `.cache/work` på plass.

## Hva en hendelse er

- **Et sted der noe skjedde.** Spilleren får et spørsmål og trykker der det skjedde, eller får stedet og velger hva som skjedde der. Etterpå forteller spillet en setning eller to og lenker til kilden.
- **`title`** er en kort tittel på hendelsen, høyst 40 tegn. Den er svaralternativ og lapp på kartet, og røper ikke stedet. **`question`** er spørsmålet, høyst 80 tegn, og røper heller ikke stedet. **`place`** er stedet slik det står når svaret er gitt.
- **`theme`** sier hvilket brett hendelsen hører til: `popkultur`, `film` eller `historie`. Brettene står i `data/datasets/norge.json`.
- **`year`** er året det skjedde. For film og TV er det året filmen eller første sesong kom, og for hendelser over flere år det første. Uten år står `null`.

## Tekstene og kildene

- **Teksten er vår egen**, høyst 220 tegn på hvert språk, så den får plass i kortet på en telefon. Den skal ikke være skrevet av fra kilden.
- **Alt i teksten skal stå på siden det lenkes til.** Kilden vises til spilleren som belegg for teksten. Et tall som er riktig, men ikke står der, tas ut eller får en annen kilde.
- **Kildene er helst oppslagsverk og institusjoner**: Store norske leksikon, Norsk biografisk leksikon, NRK, museer, filmkommisjoner og reiselivsselskapene. Wikipedia brukes når de andre mangler detaljene.
- **Der historikerne tviler, sier teksten det.** Hafrsfjord «skal ha» samlet Norge, og minnestedet i Vardø ligger der henrettelsene «trolig» fant sted.
- **Ingen ulykker og angrep med drepte i de lette brettene.** Andre verdenskrig får et eget brett.
- Tekstene ble lest mot kildene i desember 2026. En ny hendelse skal leses mot kilden sin på samme måte før den legges inn.

## Hvor nøyaktig stedet er

`at` er lengde- og breddegrad i WGS84, i den rekkefølgen. Punktet kommer fra Kartverkets stedsnavnregister, Wikidata, Wikipedia eller OpenStreetMap, og `note` sier hva det markerer og hvor det er hentet fra. `precision` sier hvor godt det treffer:

- **`exact`**: bygningen, anlegget eller minnesmerket selv, innen et par hundre meter. Det gjelder litt over en tredel, for eksempel Eidsvollsbygningen, Ullevaal stadion og Preikestolen.
- **`near`**: riktig bygd, bukt, tunnel eller dalside, innen et par kilometer. Hendelsen har et kjent sted, men ikke et kjent punkt. Brå brakk staven et sted i løypa, og punktet er skistadion.
- **`rough`**: stedet er ukjent, omstridt eller et større område, og punktet står for det. Slaget i Hafrsfjord har monumentet Sverd i fjell, Gulatinget gården Flolid og kjerringa med staven bygda Hakadal. Spillet skriver «omtrentlig sted» ved disse.

På et kart over hele landet er en prikk flere kilometer bred, så forskjellen merkes først når spilleren zoomer inn. Alle punktene ligger i kommunen stedsnavnet oppgir.

Hendelser i samme by ligger minst halvannen kilometer fra hverandre, og Oslo har høyst fire per brett. Ellers blir prikkene liggende oppå hverandre.
