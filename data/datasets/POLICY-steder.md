# Valg i byene og stedene per fylke

Temaet «Byer og steder» har to brett med byene i hele landet, og ett brett per fylke med byene og tettstedene der. Stedene er punktnivået `sted` i Norge-pakken, det samme som veimodusen bruker.

- **Utvalget er Kartverkets.** Et sted er med når N1000 setter navnet på det og regner det som by eller tettsted. Det er 670 steder utenom Oslo, fra 23 i Telemark til 87 i Vestland. Vi velger ikke steder selv.
- **De mindre stedene er ikke med.** Bygder og grender, som Stiklestad og Masi, er bare stopp langs veiene (se `data/landmarks/POLICY-underveis.md`). De har ikke `theme`, og brettene spør om `theme: tettsted`.
- **Oslo har ikke noe brett.** Der er Oslo den eneste byen. Bydelene ligger under «Bydeler».
- **Fylket er det stedet ligger i** etter kommuneflatene i N1000. De går ut i sjøen, så et sted i fjæra får også et fylke. `punkter.py steder` stopper hvis et sted ikke ligger i noe fylke.
- **To steder med samme navn i et fylke** får kommunen i navnet: Dale (Fjaler) og Dale (Vaksdal) i Vestland, og Myre (Andøy) og Myre (Øksnes) i Nordland. Navnet alene godtas når spilleren skriver svaret.
- **Kommunene er bakgrunnen**, uten navn. Hele fylket har farge, også kommuner uten et sted på brettet.
