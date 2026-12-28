# Valg i byene og stedene per fylke

Temaet «Byer og steder» har to brett med byene i hele landet, og to brett per fylke: ett med byene og tettstedene, og et vanskeligere med mindre steder. Stedene er punktnivået `sted` i Norge-pakken, det samme som veimodusen bruker.

## Byer og steder

- **Utvalget er Kartverkets.** Et sted er med når N1000 setter navnet på det og regner det som by eller tettsted. Det er 670 steder utenom Oslo, fra 23 i Telemark til 87 i Vestland. Vi velger ikke steder selv.

## Mindre steder

- **Bygder, grender og små tettsteder** fra Kartverkets stedsnavnregister, som Masi, Flåm og Avaldsnes. Det er de best kjente: `known` må være minst 8 (`WELL_KNOWN` i `punkter.py`). Hvordan tallet regnes ut, står i `data/landmarks/POLICY-underveis.md`. I praksis må stedet ha en artikkel på norsk Wikipedia.
- **Grensen er den samme i alle fylker**, så brettene er ulike store: 10 steder i Vestfold og 98 i Vestland.
- **Ett sted, ett navn.** Et mindre sted nærmere enn 1 km fra en by eller et tettsted er det samme stedet og er ikke med, som Stjørdalshalsen ved Stjørdal. Ligger to mindre steder så nær hverandre, er det best kjente med.
- **Stiklestad er ikke med**, for det er en severdighet og har sitt eget brett der.

Resten av de mindre stedene er bare stopp langs veiene og har ikke `theme`.

## Felles

- **Oslo har ikke noe brett.** Der er det for få steder av begge slag. Bydelene ligger under «Bydeler».
- **Fylket er det stedet ligger i** etter kommuneflatene i N1000. De går ut i sjøen, så et sted i fjæra får også et fylke. `punkter.py steder` stopper hvis en by eller et tettsted ikke ligger i noe fylke.
- **Steder med samme navn i et fylke** får kommunen i navnet: Dale (Fjaler) og Dale (Vaksdal) i Vestland, og Myre (Andøy) og Myre (Øksnes) i Nordland. Heter et mindre sted det samme som én by eller ett tettsted, er det bare det mindre som får den, som Førde (Sveio), Leikanger (Stad) og Bø (Drangedal). Navnet alene godtas når spilleren skriver svaret.
- **Kommunene er bakgrunnen**, uten navn. Hele fylket har farge, også kommuner uten et sted på brettet.
