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

## Folketall

Faktalinjen viser hvor mange som bor på stedet per 1. januar 2026. Tallet er fra tettstedene til SSB, som er flater rundt husene og ikke følger kommunegrensene. `tools/pipeline/tettsteder.py` finner tettstedet et sted hører til, og folketallet kommer fra tabell 14216.

- **Tettstedet må være stedet.** Det er oppkalt etter det, også med litt annen skrivemåte (Verdal og Verdalsøra), eller stedet er det eneste i det (Lom ligger i tettstedet Fossbergom). 98 av 106 byer og de fleste tettstedene har et tall.
- **Bare delen i samme kommune telles med.** Tettstedet Oslo går helt til Lillestrøm og Asker, og Stavanger/Sandnes er ett tettsted. Med delen i kommunen får Stavanger og Sandnes hvert sitt tall, og Oslo får 724 584 og ikke 1,1 millioner. Tallet kan derfor være lavere enn det SSB oppgir for hele tettstedet.
- **Et sted som har vokst sammen med en større by, har ikke noe tall**, som Lillestrøm, Spjelkavik og Raufoss. SSB teller dem ikke for seg. Det gjelder også Orkanger, som er ett tettsted med Fannrem.
- **Et sted uten tettsted har heller ikke noe tall.** SSB regner bare med tettsteder der det bor minst 200.

## Felles

- **Oslo har ikke noe brett.** Der er det for få steder av begge slag. Bydelene ligger under «Bydeler».
- **Fylket er det stedet ligger i** etter kommuneflatene i N1000. De går ut i sjøen, så et sted i fjæra får også et fylke. `punkter.py steder` stopper hvis en by eller et tettsted ikke ligger i noe fylke.
- **Steder med samme navn i et fylke** får kommunen i navnet: Dale (Fjaler) og Dale (Vaksdal) i Vestland, og Myre (Andøy) og Myre (Øksnes) i Nordland. Heter et mindre sted det samme som én by eller ett tettsted, er det bare det mindre som får den, som Førde (Sveio), Leikanger (Stad) og Bø (Drangedal). Navnet alene godtas når spilleren skriver svaret.
- **Kommunene er bakgrunnen**, uten navn. Hele fylket har farge, også kommuner uten et sted på brettet.
