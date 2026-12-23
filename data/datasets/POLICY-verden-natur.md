# Valg i naturbrettene for verden

Valgene ligger som data i `verden-natur.json` og `hav.json`. Denne filen
forklarer dem.

## Kart

Havene ligger på ett kart over hele verden. Verdenshavene går på tvers av
verdensdelskartene i `verden`, og klippet til en verdensdel blir
Atlanterhavet en stripe langs kanten. Kartet er i Equal Earth, som planen
alt hadde valgt for hele verden.

- Midten av kartet er 11 grader øst. Da ligger klippet på 169 grader vest,
  i Beringstredet, og verken Russland eller Alaska deles. Stillehavet står
  på begge kanter.
- Landene er bakgrunn med grensene sine, så det går an å finne fram. Øyer
  under 300 km² er fjernet, og kysten er forenklet til tre kilometer.
- Kartet har to svakheter. På en telefon som holdes på høykant er hele
  verden under 400 punkter bred, så små hav må zoomes fram. Og langt fra
  midten står landene på skrå, mest rundt Japan og langs vestkysten av
  Amerika. Derfor har dette kartet de store flatene. Bukter og sund hører
  hjemme på verdensdelskartene, og er ikke bygd.

## Kilde

Flatene er `ne_10m_geography_marine_polys` fra Natural Earth, samme
utgivelse og lisens som landene. Laget deler alt hav i 306 flater uten
overlapp: 7 verdenshav, 71 hav, 121 bukter, 73 sund og kanaler, og noen få
fjorder, laguner, elver og rev.

- Rev, elver og laguner er ikke med.
- Det kaspiske hav er en innsjø og er ikke en enhet. Det tegnes som vann.
- Scotiahavet, Drakestredet og Luzonstredet er bare småbiter i kilden og
  går inn i havet rundt.

## Enheter

Kartet har 63 enheter: de fem verdenshavene og 58 hav, bukter og sund.
Listen står i `hav.json`. Utgangspunktet er flatene kilden viser på kart
over hele verden (`scalerank` 0 til 3), og i tillegg Øst-Sibir-havet og
Salomonsjøen, som er like store.

- Alle andre flater legges til enheten de har lengst grense mot. Det gjør
  `tools/pipeline/hav.py`, og `into` i `hav.json` overstyrer.
- Middelhavet har dermed med seg Adriaterhavet, Tyrrenhavet, Egeerhavet og
  de andre delene, og blir 2,5 millioner km², som i Store norske leksikon.
  Østersjøen har med Bottenvika og Finskebukta, Svartehavet har med
  Asovhavet og Marmarahavet, og Nordsjøen har med Skagerrak og Kattegat.
- Sargassohavet har ingen kyst og er en del av Atlanterhavet.
- Foxe Basin er lagt til Hudsonbukta for hånd. Ellers gikk det til
  Hudsonstredet.
- Kilden deler Atlanterhavet og Stillehavet i nord og sør. Her er de én
  enhet hver.

Et verdenshav er to ting. Som enhet på brettet med alle havene er det det
åpne havet uten randhavene. På brettet «Verdenshavene» er det hele havet,
med randhavene sine.

## Verdenshav

Det er fem. Den internasjonale hydrografiske organisasjonen har fire, men
det er vanlig å regne havet sør for 60 grader sør som Sørishavet, og slik
tegner kilden det.

Hvert hav hører til ett verdenshav, og `hav.json` sier hvilket. Der
kildene er uenige, følger valget omtalen i Store norske leksikon:

- Norskehavet, Grønlandshavet, Labradorsjøen, Davisstredet, Baffinbukta,
  Hudsonstredet og Hudsonbukta hører til Atlanterhavet. Den internasjonale
  inndelingen regner flere av dem til Polhavet, så Polhavet er 10
  millioner km² her og 16 i leksikonets tabell.
- Timorsjøen og Australbukta hører til Indiahavet. Havene mellom øyene i
  Indonesia hører til Stillehavet.

## Navn

Navnene på bokmål og engelsk kommer fra Wikidata, som kilden peker til med
`wikidataid`. De er oppslagsordene i Store norske leksikon: Sør-Kina-havet,
Det karibiske hav, Indiahavet og Polhavet.

- Fire er rettet i `rename`, fordi leksikonet skriver dem annerledes:
  Biscayabukta, Persiabukta, Hudsonstredet og Andamansjøen.
- Andre skrivemåter i Wikidata godtas som svar, som Karibhavet, Nordishavet
  og Det indiske hav. Bindestreker og mellomrom teller ikke, så
  Sørkinahavet er også riktig.

## Brett

- **Verdenshavene** spør om de fem, med randhavene som en del av dem.
- **Kjente hav** er 32 hav valgt for hånd: de største randhavene og de som
  ligger rundt Europa. Listen står i `codes`.
- **Alle havene på kartet** spør om alle 63 enhetene.

Sund og bukter kan bli egne brett på verdensdelskartene. Kilden har mange
av dem, men ikke Hormuzstredet og Beringstredet, og Gibraltarstredet og
Bosporos er bare noen få kvadratkilometer.
