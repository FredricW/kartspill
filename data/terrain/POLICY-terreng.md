# Valg i terrenglagene

Terrenglagene er høyde, skog og tettbebyggelse som tegnes oppå kartene, så
det går an å kjenne igjen fjell og daler. De er en hjelp til å finne fram og
skal være grove. Hvert lag kan slås av og på i innstillingene.

Lagene ligger i `assets/terrain`, i egne filer og ikke i kartpakkene. Alle
utgaver av et kart deler dem, og de tre kartene over Norge har ett sett.
`tools/pipeline/build.sh terreng` lager dem, og definisjonene i denne mappen
sier hvilke kart hvert sett passer til.

## Høyde

- **Kilde.** Høydemodellen ETOPO 2022 fra NOAA. Verdensdelene bruker utgaven
  med 60 buesekunder mellom punktene, og Norge den med 15.
- **Trinn.** Norge deles ved 300, 600, 1200 og 1800 meter over havet, og
  verdensdelene ved 500, 1000, 2000 og 4000. Det laveste trinnet i Norge er
  lavt nok til at dalene på Østlandet og Finnmarksvidda synes.
- **Lagene ligger oppå hverandre.** Et lag er alt land fra et trinn og
  oppover, og hvert lag legger samme slør over kartet. Høyere land dekkes av
  flere lag og blir mørkere i lyst utseende og lysere i mørkt.
- **Hvor grovt.** Høydemodellen jevnes ut før kurvene trekkes: 400 meter i
  Norge, 3 km i Europa, 6 km i Asia og 5 km i de andre verdensdelene. Flekker
  og hull som er mindre enn noen få slike ruter, er tatt bort.
- **Is regnes som land.** Grønland har høyden til isen.

## Skog

Flatene med skog i Kartverkets N1000, forenklet til omtrent 600 meter.
Skogholt og lysninger under 4 km² er tatt bort. Natural Earth har ikke skog,
så verdensdelene har ikke dette laget.

## Tettbebyggelse

- **Norge.** Tettbebyggelse og industriområder i N1000.
- **Verdensdelene.** Byflatene i Natural Earth som er minst 100 km². Mindre
  byer blir prikker som støyer mer enn de hjelper i den målestokken.

## Mot kyst og vann

- **Lagene klippes mot landet på kartet.** De tre kartene over Norge har hver
  sin kystlinje, og lagene klippes mot det som er land på alle tre. Landet er
  det kartpakken tegner, med hjørnene rundet av, så lagene bygges etter
  pakkene.
- **Innsjøer og isbreer med navn er holdt utenfor i Norge.** De er flater det
  spørres om på naturkartet, og står klart fram der. På de andre kartene over
  Norge blir de lyse felt i fjellet.
- **Nabolandene på kartene over Norge har ikke terreng.**
