# Redaksjonelle valg for verdenskartet

Valgene ligger som data i `verden.json`. Denne filen forklarer dem.

## Hvilke land det spørres om

196 land: de 193 medlemslandene i FN, pluss Vatikanstaten, Palestina og
Kosovo, som Norge anerkjenner.

Taiwan, Vest-Sahara og avhengige områder som Grønland, Puerto Rico og
Ny-Caledonia tegnes, men det spørres ikke om dem.

## Grenser

Grensene kommer fra Natural Earth 1:10 mill. i utgaven med svensk
synspunkt, som ligger nærmest norsk syn. Der er Somaliland en del av
Somalia og Nord-Kypros en del av Kypros.

- Åland tegnes som en del av Finland.
- Guantánamo-basen tegnes som en del av Cuba.
- Oversjøiske områder som er en del av moderlandet, for eksempel Fransk
  Guyana, har moderlandets kode og er derfor ikke egne spørsmål.

## Land i to verdensdeler

| Land | Brett |
|---|---|
| Russland | Europa og Asia |
| Tyrkia, Georgia, Armenia, Aserbajdsjan, Kasakhstan | Asia |
| Kypros | Europa |
| Egypt | Afrika |

## Kart

Hver verdensdel har sitt eget kart i flatetro asimutalprojeksjon med
sentrum midt i verdensdelen. Øyer under 4 km² fjernes, men den største
delen av hvert land beholdes, så små øystater ikke forsvinner.

Grensene forenkles til omtrent 1 km i Europa og 2 km i de andre
verdensdelene. Etterpå rundes hjørnene av med en radius på høyst 3 km i
Europa og 6 km ellers (`rounding` i `verden.json`), så grenser og kyst ikke
får skarpe knekker.

## Navn

Navnene kommer fra Unicode CLDR. `rename` i `verden.json` overstyrer der
CLDR bruker en form som er uvanlig på norsk, for eksempel «Myanmar
(Burma)». `alt` lister andre skrivemåter som godtas som svar.

## Hovedsteder

Stedene kommer fra Natural Earth og navnene fra Wikidata. Reglene ligger
i `hovedsteder.json`.

- Land med flere hovedsteder får den offisielle: Pretoria, Sucre,
  Yamoussoukro, Dodoma, Porto-Novo og Naypyidaw.
- Gitega er lagt inn for Burundi, Yaren for Nauru og Ramallah for
  Palestina, fordi kilden mangler dem.
- Jerusalem står som hovedstad i Israel, slik kilden har det. Norge har
  ambassaden sin i Tel Aviv.
