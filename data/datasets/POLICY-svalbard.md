# Valg i brettene for Svalbard og Jan Mayen

Valgene ligger som data i `svalbard.json` og som regler i
`tools/pipeline/svalbard.py`. Denne filen forklarer dem.

## Kilder

Alt er fra Norsk Polarinstitutt, lastet ned som filer fra data.npolar.no.
Kartverkets kartdata dekker ikke Svalbard og Jan Mayen.

- **Land og isbreer på Svalbard** er kartet i målestokk 1:1 mill. (S1000).
  Det er like grovt som N1000, som Norgeskartet bruker.
- **Land, laguner og isbreer på Jan Mayen** er kartet i 1:50 000 (J50). Øya
  fyller skjermen alene, og da er kartet i 1:1 mill. (J1000) for grovt.
- **Navnene** er instituttets stedsnavn for Svalbard (S0) og Jan Mayen (J0).
  Hvert navn har et sted, en terrengform og målestokken kartet setter navnet
  i. Det siste er det brettene velger på.
- **Høydepunktene og veiene** er fra kartet i 1:250 000 (S250). S1000 har
  ingen av delene.
- **Lisensen er CC BY 4.0** for alle datasettene, og instituttet skal
  krediteres. Lisensfilen som følger med kartdataene sier at den skal følge
  med alle kopier og avledede data. Den ligger umodifisert i
  `assets/lisenser/norsk-polarinstitutt`, ved siden av kartpakken.

## Egen pakke med to kart

`svalbard` er en egen pakke, som `norge-bydeler`. Svalbard ligger for langt
nord og øst til å stå på Norgeskartet: i UTM-sone 33 ville kartet over Norge
blitt halvannen gang så høyt, med åpent hav i midten.

- **Kartet `svalbard`** har en flatetro projeksjon med sentrum på 78° nord og
  20° øst, midt i øygruppa. Instituttets egne kart bruker UTM-sone 33, der
  Kvitøya ligger 18 grader på skrå.
- **Bjørnøya og Hopen står på sin rette plass.** Bjørnøya ligger over 200 km
  sør for Sørkapp, og med den er kartet 725 km høyt og 460 km bredt. Det passer
  en telefon som holdes på høykant, så øya trenger ingen egen rute.
- **Kartet `jan-mayen`** har sentrum midt på øya. Se «Jan Mayen» under.

## Øyene

- **En øy er en landflate i S1000 med et øynavn på kartet i 1:1 mill.**
  Navnet står som et punkt, og øya er flaten punktet ligger på, eller den
  nærmeste flaten når navnet står inntil 500 meter fra land. Står flere navn
  på samme flate, vinner det kartet setter størst.
- **Øya må være minst 4 km².** Mindre øyer er under to punkter brede når hele
  Svalbard er på skjermen. Ti øyer med navn faller bort, blant dem
  Karl XII-øya og Foynøya. De tegnes, men det spørres ikke om dem.
- **Kong Karls Land og Sjuøyane er øygrupper og spørres om samlet.** Kong
  Karls Land står med samme skrift som Spitsbergen på kartet, og er Kongsøya,
  Svenskøya og Abeløya. Sjuøyane er bedre kjent enn øyene i gruppa. Listene
  står i `svalbard.py`.
- **Andre navn i flertall er ikke med,** som Tusenøyane og Bastianøyane. De er
  grupper av holmer uten én flate.
- Det gir 27 øyer. **«De store øyene»** er de ni som står i bestillingen:
  de åtte kartet setter i største skrift, og Kvitøya.
- **Holmer uten navn er bakgrunn** det ikke kan trykkes på. Innsjøene i S1000
  er ikke trukket fra landet.

## Steder som punkter

Bosetninger, fjorder, isbreer, fjell, verneområder og landområder er punkter
oppå øyene, og kan spilles med nål. Sjøen er ikke en flate i kildene, så
fjordene kan ikke være flater som på fastlandet. Isbreene henger sammen i
noen få store flater uten skille mellom breene, så de er også punkter.

Regelen er den samme som for naturbrettene på fastlandet: **utvalget er
kartets.** Et navn er med når Polarinstituttet setter det på kart i
1:1 mill. eller mindre målestokk. Et navn som er en linje i kilden, står midt
på linjen.

- **Bosetninger og stasjoner (13).** Bosetningene, husklyngene og de
  historiske bosetningene på kartet: Longyearbyen, Barentsburg, Ny-Ålesund,
  Sveagruva, Pyramiden, Grumantbyen, Hiorthhamn, Tunheim og Smeerenburg.
  Sveagruva er lagt ned og ryddet bort, men står i registeret. I tillegg
  kommer fire stasjoner, valgt for hånd: Bjørnøya radio, Hopen radio og den
  polske stasjonen i Hornsund, som kartet i 1:1 mill. tegner bebyggelse ved,
  og Isfjord radio.
- **Fjorder og sund (59).** 38 fjorder, 19 sund og de to buktene som heter
  fjord: Recherchefjorden og Tjuvfjorden. **«Kjente fjorder og sund»** er 24
  av dem, valgt for hånd. Kildene har verken areal eller lengde å velge
  etter.
- **Landområder (21).** Navnene på landene Spitsbergen og Nordaustlandet er
  delt i, som Nordenskiöld Land og Ny-Friesland. Barentsøyområdet og
  Edgeøyområdet er ikke med.
- **Isbreer (115).** **«Fonner og jøkler»** er de 27 som heter fonn eller
  jøkul, altså iskappene og brefeltene. Resten er brearmer.
- **Fjell (250).** Se «Høyde» under.
- **Verneområder (13).** De sju nasjonalparkene og de seks naturreservatene.
  De står bare på kart i større målestokk og er med uansett. Fuglereservatene
  er ikke med, for de er femten små områder. Et verneområde er et punkt
  og ikke en flate. Miljødirektoratet har flatene, og de er ikke hentet.

Nes, bukter, daler, halvøyer og innsjøer er ikke med.

## Høyde

- **Høyden til et fjell er den stedsnavnregisteret oppgir.** Registeret har
  høyden til 69 av de 250 fjellene. Den står ikke i filene, så
  `svalbard.py` slår opp hvert fjell på nett én gang og lagrer svarene.
- **Ellers er det høydepunktet i S250,** det høyeste innen 1,5 km fra
  navnet. Det gir 132 høyder til, og 49 fjell står uten.
- Registeret går foran, fordi kartet har 1613 meter ved Perriertoppen, som er
  1712.
- **«Høye fjell»** er de 20 høyeste blant fjellene kartet navngir, ikke en
  offisiell liste. Ceresfjellet, Chadwickryggen og Galileotoppen er over
  1600 meter, men står ikke på kartet i 1:1 mill. og er ikke med.

## Jan Mayen

Øya har et eget lite kart, og ett brett med 15 steder.

- **Hvorfor eget kart.** Jan Mayen ligger rundt 1000 km fra Svalbard og er
  rundt 55 km lang. På et kart med begge ville øya vært en prikk.
- **Stedene** er navnene på land som står på kart i 1:500 000 eller mindre:
  Beerenberg, Olonkinbyen, Nord-Jan, Sør-Jan, Sørlaguna, Nordkapp, Sørkapp,
  de to største breene, Nylandet, Rekvedbukta og Engelskbukta. Grunner og
  djup i sjøen er ikke med. Nordlaguna, Eggøya og Kvalrossbukta er lagt til
  for hånd.
- **Lagunene er trukket fra landet,** for de er det som gjør øya lett å
  kjenne igjen.
- **Kodene har `jm` foran nummeret,** for registeret til Jan Mayen har sine
  egne numre.
- **Hvor øya ligger i forhold til fastlandet, sier dette kartet ingenting
  om.** Det hører hjemme på et oversiktsbrett over Norskehavet og
  Barentshavet, med fastlandet, Svalbard, Bjørnøya, Jan Mayen og nabolandene.
  Det er ikke laget. Natural Earth har landet til et slikt kart.

## Navn

- **Navnene er Polarinstituttets,** som er de offisielle. De er de samme på
  bokmål og engelsk.
- **Russiske bosetninger** godtas med flere skrivemåter: «Pyramida»,
  «Piramida» og «Пирамида» for Pyramiden, «Grumant» og «Грумант» for
  Grumantbyen, og «Баренцбург» for Barentsburg.
- **Den polske stasjonen** heter Polska Stacja Polarna i registeret.
  «Hornsund», «Hornsund polarstasjon» og «Den polske polarstasjonen» godtas.
- **Andre skrivemåter:** «Svea» for Sveagruva, «Longyear» for Longyearbyen,
  «Kapp Linné» for Isfjord radio, «Forlandet» for Prins Karls Forland og
  «Vest-Spitsbergen» for Spitsbergen. Engelske navn på de store øyene godtas
  også, som «Bear Island» og «North East Land».
- Skrivemåtene står i `alt` i `svalbard.json`, med nummeret i
  stedsnavnregisteret som kode: øyene øverst i filen, og stedene på nivået
  de hører til.

## Tall

Arealet til en øy er målt i kartet før det forenkles. Kartet er flatetro, så
arealet kan måles rett i det. S1000 er et grovt kart, og tallene er noen
prosent lavere enn dem oppslagsverk oppgir.

## Terrenglag

Høyde, isbreer og de få veiene. Se `data/terrain/POLICY-terreng.md`.

## Forsiden

Brettene har én flis, «Svalbard», i seksjonen «Norge», etter naturflisene og
før «Hendelser». Fjellene og fjordene på Svalbard står ikke sammen med dem på
fastlandet, for de er på et annet kart. Brettet for Jan Mayen står under en
egen overskrift nederst på siden.
