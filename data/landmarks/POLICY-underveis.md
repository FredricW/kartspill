# Valg i stoppene langs en vei

En rute i veimodusen spør om stedene veien går forbi. Målet er å lære plassene folk som kjører der kjenner. Nær en by er det tettstedene, men på en lang og tom strekning er det en grend, en fjellovergang eller en foss. Utvalget gjøres i `kart-core::waypoints`, og `just stops Oslo Ålesund` skriver det.

## Tre slag stopp

- **Byer og tettsteder** er dem N1000 setter navnet på. De er alltid stopp når veien går nærmere enn 2,5 km. En større by kan ligge lenger unna, se under.
- **Severdigheter** er dem i `norge.json` og `underveis.json` i denne mappen. De er stopp også nær tettsteder, men ikke nærmere enn 2 km fra et annet stopp, for da er rekkefølgen ikke noe å gjette på, og ikke de første og siste 8 kilometerne, der de ligger i byen ruten går mellom.
- **Mindre steder** er resten av tettstedene, tettbebyggelsene, bygdene og grendene i Kartverkets stedsnavnregister. De er bare stopp når det er mer enn 17 km mellom to stopp. Da deles strekningen av det best kjente stedet på den, til den er kort nok.

## Hvor langt unna en større by kan ligge

Punktet til en by er midt i den, og hovedveien går gjerne utenom. Hamar ligger 2,5 km fra E6 og Sandefjord 3,2 km fra E18, men de er byene folk som kjører der kjenner. Har byen minst 5000 innbyggere, får den derfor omtrent sin egen radius i tillegg til de 2,5 kilometerne: 0,4 km ganger roten av folketallet i tusen, og høyst 5 km til sammen.

- **Elverum (16 000) får 4,1 km, Hamar (28 000) 4,6 km og Tønsberg (38 000) 5 km.** Kleppestø (25 000) får 4,5 km og er ikke med på veiene gjennom Bergen, for det ligger på den andre siden av fjorden.
- **En by som ligger mer enn 2,5 km unna, viker for en severdighet ved veien.** Tusenfryd er stoppet på E6, og ikke Ski, som er 1 km lenger fram og 3,9 km unna.
- **Et sted uten folketall får bare 2,5 km.** Det gjelder Lillestrøm, som SSB regner som en del av Oslo (`data/datasets/POLICY-steder.md`).

## Ruter mellom adresser

En rute som er hentet mellom to adresser kan være noen få kilometer, og da er stoppene bydeler og strøk i én by. Avstandene over er for ruter mellom to byer. På en rute som begynner eller slutter på en adresse, krymper de med lengden (`Spacing::local`):

- Er ruten 170 km eller mer, er de som mellom to byer.
- Er den kortere, er de tilsvarende kortere. På en tur på 10 km fylles strekninger på over 1,2 km, stoppene ligger minst 400–500 meter fra hverandre, og et sted må ligge nærmere enn 1,25 km fra veien.
- En større by får hele radien sin i tillegg når turen er 50 km eller mer, og mindre på en kortere tur. Radien er like stor uansett hvor langt en kjører, så den krymper ikke like mye som de andre avstandene. Da er Hamar med på 70 km langs E6, men en by noen kilometer unna er ikke med på en tur på 10 km.
- Steder bak starten og bak målet er ikke med, utenom byen adressen ligger i.

## Hvor kjent et mindre sted er

Registeret skiller ikke Bjorli fra Øverdalen, som begge er bygdelag. Kjentheten (`known`) er summen av:

- antall Wikimedia-sider om stedet, høyst 20, når det har en artikkel på norsk Wikipedia. Artikler på svensk og cebuano alene teller ikke, for der har en robot skrevet om nesten alle steder. Koblingen er stedsnummeret i Wikidata (P1850)
- 5 når registeret regner det som et tettsted
- 5 når N1000 setter navnet på det

En grend må ha en artikkel for å være med. Et sted taper 3 per kilometer det ligger fra veien. Steder under 5 fyller bare strekninger på over 30 km.

## Severdighetene i `underveis.json`

- De har samme form og regler som i `POLICY-severdigheter.md`, men er med bare langs veiene, ikke på brettene under «Severdigheter». De er plasser folk kjenner fordi de kjører forbi: fjelloverganger, bruer, ferjekaier, fosser og fornøyelsesparker.
- **Punktet er der veien går forbi.** En fjellvidde har punktet ved fjellstua eller toppen av veien, med `precision` satt til `rough` eller `near`.
- **Fjorder, innsjøer og elver er ikke stopp i seg selv.** Veien følger dem gjerne i mil etter mil, så de har ikke ett sted i rekkefølgen. Det som krysser dem har det, som Hardangerbrua og Slettafossen.
- **Ligger to severdigheter ved siden av hverandre, er den ene med.** Hunderfossen står for Lilleputthammer og Hafjell også, og nevner dem i `place`.
- **Teksten røper ikke neste stopp.** Den vises rett før neste spørsmål, så teksten ved en ferjekai sier ikke hvor ferja går.
- **Et sted er med én gang.** Står severdigheten også i stedsnavnregisteret, som Grotli, tar `kart-tools pack` ut det mindre stedet.
- Teksten bygger på siden det lenkes til. Koordinatene er fra Wikipedia, Kartverket eller OpenStreetMap, og `note` sier hva de er sjekket mot.

Spørsmålet røper ikke at svaret er en severdighet. Den tegnes som en rute på spissen, men på en reise først når bilen er framme.
