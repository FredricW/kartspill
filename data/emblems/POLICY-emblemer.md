# Valg for flagg og våpen

Filene i `assets/emblems` bygges av `just emblems`. Dette er valgene bak dem.

## Hvor bildene kommer fra

- **Wikidata sier hvilket bilde som gjelder.** Et land finnes på ISO-koden (P297) og får bildet i «flagg» (P41). Et fylke finnes på ISO 3166-2-koden (P300), en kommune på kommunenummeret (P2504), og begge får bildet i «våpen» (P94).
- **Bare det som gjelder i dag.** Et bilde eller en kode med sluttdato hoppes over, og et foretrukket bilde går foran de andre. Har en kode fortsatt flere bilder, stopper skriptet, og ett velges for hånd i `PICK` i `tools/pipeline/emblemer.py`.
- **Bildene hentes fra Wikimedia Commons** som PNG i dobbel høyde og skaleres ned i `kart-tools emblems`.
- **Filen som er brukt, låses** i `kilder-<nivå>.json` sammen med opphav og lisens. Et nytt bygg gir samme bilder. `emblemer.py <nivå> --oppdater` spør Wikidata på nytt.

## Redaksjonelle valg

- **Flagget er det som er i bruk i landet**, slik Wikidata oppgir det. Afghanistan har derfor Talibans flagg, og Syria flagget fra 2025. Det er et annet prinsipp enn for grensene, som tegnes slik norske myndigheter ser dem. Vil vi ha et annet flagg, legges det i `PICK`.
- **Områder uten egen ISO-kode har ikke flagg.** Det gjelder fem områder i Natural Earth som det heller ikke spørres om.
- **Avhengige områder har sitt eget flagg** når Wikidata har ett, også der flagget ikke er offisielt.
- **Oslo har samme våpen som kommune og fylke.**
- **Våpen, ikke logo.** Noen kommuner bruker en logo i tillegg til våpenet. Spillet viser våpenet.

## Lisenser

De fleste bildene er offentlig eiendom eller CC0. Norske kommune- og fylkesvåpen er vedtatt av offentlig myndighet og regnes som fri etter åndsverkloven § 14, men noen tegninger er lagt ut med en lisens av den som tegnet dem. `kart-tools emblems` legger hver fil som krever navngiving i kildelisten i emblemfilen, og appen viser dem under «Kartdata».

Straffeloven § 165 forbyr å bruke offentlige våpen slik at det ser ut som noe er offentlig godkjent. Spillet viser dem bare for å kjenne dem igjen.

## Størrelse

Flagg lagres høyst 120 piksler høye og 240 brede, og våpen høyst 144 i begge retninger. Gjennomsiktige kanter skjæres bort først, så alle fyller rammen sin. Bildene lagres med en tabell på 64 farger. Det er nok til flatene og overgangene langs kantene, og gir en tredel av størrelsen.
