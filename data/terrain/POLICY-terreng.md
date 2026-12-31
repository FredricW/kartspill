# Valg i terrenglagene

Terrenglagene er høyde, isbreer, skog, tettbebyggelse, innsjøer, elver,
veier, jernbane og kraftnett som tegnes oppå kartene, så det går an å kjenne
igjen fjell, daler og hvor folk ferdes. De er en hjelp til å finne fram og
skal være grove. Hvert lag kan slås av og på i
innstillingene.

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
  Norge, 3 km i Europa, 6 km i Asia, 5 km i de andre verdensdelene og 12 km
  på kartet over hele verden. Flekker
  og hull som er mindre enn noen få slike ruter, er tatt bort.
- **Is regnes som land.** Grønland har høyden til isen.

## Høydene i 3D

I 3D skygges og heves kartet etter et rutenett med høyder, som ligger i samme
fil som lagene. `tools/pipeline/build.sh hoyder` lager det, og `kart-tools`
legger det i filen.

- **Kilde.** Norge og byene bruker Nasjonal høydemodell fra Kartverket, og
  Svalbard og Jan Mayen terrengmodellene fra Norsk Polarinstitutt.
  Verdensdelene bruker ETOPO 2022 med 30 buesekunder. Den første utgaven brukte
  ETOPO i Norge også, men den har rundt en halv kilometer mellom høydene, og
  tindene i Sunnmøre ble runde hauger.
- **Rutene** er 100 meter i Norge og på Svalbard, og 25 i byene og på Jan Mayen.
  Med 50 meter i Norge ble det knapt mer å se, men tre ganger så mye å lagre.
  Europa har 1 km, USA 1,25, de andre verdensdelene 2 og hele verden 5.
- **Lag.** Et grovt rutenett dekker hele kartet, og ligger i minnet hele tiden.
  Oppå det kommer to eller tre lag med halvparten så brede ruter hver gang. De
  ligger i fliser og har bare det de grovere mangler. Appen pakker ut flisene
  rundt det spilleren ser, for hele Norge med 100 meter tar over 400 MB.
- **Avrunding.** Lagene pakkes med tap (`kart-core::wavelet`). I Norge er
  høydene i snitt 3 meter feil, og de tar en firedel av plassen de ville tatt
  uten tap. Feilen er en myk ujevnhet, og den synes ikke i skyggene.
  Verdensdelene rundes grovere av, for ellers ville de tatt mest plass. Trinnet
  hvert lag rundes av til, står i `hoyder` i `tools/pipeline/build.sh`.
- **Havet er null.** Havbunnen er ikke med i snittet langs kysten.
- **Naboland tones ut.** Høydene er hele til 3 % av den lengste siden av kartet
  fra enhetene, og borte ved 6 %. Kartet tegnes knapt lenger ute. Uten
  overgangen ville riksgrensen sett ut som et stup.
- **Over grensen tar ETOPO over.** Kartverkets modell slutter et stykke inn i
  nabolandene. Der glir den over i ETOPO over ti kilometer.
- **Snøen er pynt.** Den ligger over en grense som følger breddegraden, omtrent
  der det er snø tidlig på sommeren (`kart-core::snow`). I Tibet er grensen
  flyttet opp, for der er det for tørt til at vidda er hvit. Topper og rygger
  får snø før viddene, så fargene på brettet synes mellom dem. På Svalbard er
  det mindre snø enn i virkeligheten av samme grunn.
- **De minste rennene i liene er tegnet** av skyggeren, og finnes ikke i
  høydene. De følger fallet, og begynner der høydene ikke har flere detaljer.
  De er bare skygge, så de flytter ikke terrenget.
- **Fjellene er høyere enn i virkeligheten**, 3,6 ganger når visningen er 120
  kilometer bred. Et større utsnitt hever dem mer og et mindre hever dem
  mindre, for ellers ville de ikke synes, eller fylt hele skjermen.

## Havet i 3D

I 3D er havet lyst på grunnene og mørkere på dypet, og formene på bunnen synes
svakt. I 2D er havet bakgrunnen, som før. `tools/pipeline/build.sh dybder` lager
rutenettene, og de ligger i samme fil som høydene.

- **Kilde.** Dybdene i ETOPO 2022 med 30 buesekunder, og 15 rundt Norge,
  Svalbard og Jan Mayen.
- **Rutene** er rundt 1/800 av den lengste siden av kartet: 2 km i Norge, 6 i
  Europa og 22 på kartet over hele verden. Fargene er myke, så finere ruter
  ville knapt synes. I byene er de 300 meter, og dybdemodellen er grovere enn
  det, så fjordene der er bare omtrent riktige.
- **Kvadratroten av dybden lagres.** Da er det like mange trinn på
  kontinentalsokkelen som i dyphavet, og det er på sokkelen kysten vår er.
- **Snittet i en fjord er av bare fjorden,** og ikke av landet rundt. Ellers
  ble Sognefjorden like lys som en strand.
- **Havet fortsetter inn under landet,** for kysten på kartet er finere enn
  rutene. Fem til ni ruter inne på land er det borte. Et sted der kartet
  slutter midt i landet, som Russland ved Ural, får derfor ikke hav utenfor.
- **Havet når lenger ut enn kartet** og svinner hen med avstanden fra brettet.
- **Glitteret er pynt.** Det endrer seg når kartet flytter seg, og ligger
  stille ellers, så et stille kart ikke bruker strøm.
- **På brettene over havene** ligger formene på bunnen oppå flatene det spørres
  om, med et svakt slør i havfargen. Havene brettet ikke spør om, ser ut som
  havet på de andre kartene.

## Isbreer

Isen er et eget lag på Svalbard og Jan Mayen, der den dekker over halvparten
av landet. Laget er et lyst slør, så is og bart land skiller seg fra
hverandre også der høyden er den samme. Det er på til vanlig. Fastlandet har
ikke laget: breene med navn er flater det spørres om på naturkartet.

## Skog

Flatene med skog i Kartverkets N250, forenklet til omtrent 150 meter.
Skogholt og lysninger under 0,25 km² er tatt bort. Den første utgaven brukte
N1000 og 600 meter, og på nært hold ble skogen store kantete flak som ikke
fulgte dalene. Laget er på 2,2 MB, sju ganger så mye som før. Natural Earth har
ikke skog, så verdensdelene har ikke dette laget.

## Tettbebyggelse

- **Norge.** Tettbebyggelse og industriområder i N1000.
- **Verdensdelene.** Byflatene i Natural Earth som er minst 100 km². Mindre
  byer blir prikker som støyer mer enn de hjelper i den målestokken.

## Innsjøer

Innsjøene er på til vanlig. De tegnes over de andre flatene med en dekkende
farge, den samme som elvene, så vannet henger sammen.

- **Norge.** Innsjøene i N250 som er minst 0,2 km², forenklet til omtrent
  80 meter. Innsjøene med navn er grovere på naturkartet. De andre lagene har
  hull bare der det er vann begge steder, så det ikke blir en bar stripe langs
  bredden.
- **Verdensdelene.** Innsjøene i Natural Earth, forenklet til omtrent en
  tidel av rutene høydelagene bygger på: 300 meter i Europa og 600 i Asia. De minste er på 18 km² i
  Europa og USA, 50 i de andre verdensdelene, 72 i Asia og 288 på kartet over
  hele verden. Mindre innsjøer synes ikke i den målestokken.
- **Brett som spør om innsjøer viser dem ikke.** Der er innsjøene flatene
  spilleren skal finne. Laget ville dekket svarene, og vist innsjøer det ikke
  går an å trykke på.
- **Noen innsjøer er skåret ut av landet på kartet:** de store i Nord-Amerika
  på kartet over USA, Det kaspiske hav på kartene over Asia og hele verden, og
  lagunene på Jan Mayen. De fylles med samme farge, så de ser ut som de andre
  innsjøene og ikke som havet.

## Elver

Elvene er streker i én klasse, og er på til vanlig. De ligger under veiene.

- **Norge.** Hovedelvene i elvenettet til NVE (ELVIS) som har et nedbørfelt på
  minst 500 km², forenklet til omtrent 80 meter, som innsjøene. Det gir rundt 180 elver.
  Med lavere grense ble hele landet blått på en telefon. N1000 har også elver,
  men deler dem i korte stykker etter bredden, uten navn eller størrelse, så
  de store lar seg ikke skille ut som hele elver.
- **Verdensdelene.** Elvene i Natural Earth til og med rang 6, som for veiene.
  Kartet over hele verden har bare dem til og med rang 3.
- **Elvene går gjennom innsjøene.** Da henger de sammen også der en innsjø er
  for liten til å være med. Unntaket er innsjøene med navn i Norge, for en
  strek tvers over flaten det spørres om ville forstyrret.
- **Elver langs riksgrensen,** som Tana og Pasvikelva, følges halvannen
  kilometer inn i nabolandet. Grensen svinger fra side til side i elva, og
  uten det ble den hakket opp.

## Veier

Veiene er streker i to klasser: hovedveier og resten. Spilleren velger
mellom ingen veier, hovedveiene og alle. Hovedveiene er forvalgt, for de er
nok til å kjenne seg igjen og lar kartet være enkelt.

- **Norge.** Bilveiene i Kartverkets N1000. Europaveier og riksveier er
  hovedveier, og fylkesveiene er resten. Kommunale og private veier er ikke
  med: N1000 har bare et utvalg av dem, og de sier lite om landet. Veiene er
  forenklet til omtrent 200 meter.
- **Verdensdelene.** Veiene i Natural Earth, som gir hver vei en rang for
  hvor viktig den er. Slaget (motorvei, hovedvei) står bare for noen
  verdensdeler, så rangen bestemmer: den øverste rangen (3) er hovedveier,
  og resten går til og med rang 6. Enda mindre veier blir et tett nett i den
  målestokken. Veiene er forenklet like grovt som høydelagene.
- **Hele verden.** Kartet med havene har bare veiene med den øverste
  rangen, og ingen av dem er hovedveier. I den målestokken dekker de
  landet og tar blikket fra havene, så de vises bare når spilleren velger
  alle veiene.
- **Ferjer er ikke med.** En vei slutter ved kaia og fortsetter på den andre
  siden.
- **Broer og tunneler er veier.** Derfor klippes ikke veiene i Norge mot
  landet. I verdensdelene klippes de, så ingen vei ligger igjen på en øy
  kartet har tatt bort. Da forsvinner også broene over sund, som er for
  korte til å synes.
- **Veiene til veimodusen er noe annet.** De ligger i kartpakken, henger
  sammen i ett nett og har ferjene med. Veiene her er bare til å se på.

## Jernbane

- **Norge.** Sporene i drift fra Bane NORs banenettverk, både banene med
  persontog og godsbanene. Nedlagte baner, museumsbaner og T-bane er ikke
  med. Sporene er forenklet til omtrent 100 meter, halvparten av veiene,
  for stasjonene på jernbanebrettene skal ligge på dem.
- **Slått av til vanlig.** Kartet er enklere uten, og hovedveiene viser alt
  hvor folk ferdes. Brettene som spør om stasjoner viser jernbanen uansett.
- **Sviller på tvers.** Jernbanen tegnes som en strek med korte tverrstreker,
  slik kart pleier å vise den. Fargen alene skilte den ikke godt nok fra
  veiene, særlig for den som ser dårlig forskjell på farger. Svillene står
  fast på kartet og holder omtrent samme avstand på skjermen. Når kartet
  zoomes ut, tones annenhver sville bort før avstanden dobles.
- **Bykartene og verdensdelene har ikke jernbane.** I en by ville T-bane og
  trikk hørt med, og de er ikke i kilden.
- **Broer og tunneler er spor**, som for veiene.
- Valgene for stasjonene står i `data/datasets/POLICY-baner.md`.

## Kraftnett

Transmisjonsnettet fra NVE, forenklet til omtrent 200 meter. Det har sin egen
bryter og er av til vanlig, men brettene som spør om kraftverk viser det
uansett. Streken er stiplet, så den skiller seg fra veiene og jernbanen uten
fargen. Bare kartene over Norge har laget. Valgene står i
`data/datasets/POLICY-kraft.md`.

## Svalbard og Jan Mayen

Kartene i `svalbard` har egne lag, som står i `svalbard.json`.

- **Høyden** er ETOPO 2022 med 15 buesekunder, delt ved 200, 400, 700 og
  1000 meter over havet. Trinnene står tettere enn på fastlandet, for det
  høyeste fjellet på Svalbard er 1713 meter. Svalbard er jevnet ut til
  400 meter og Jan Mayen til 200. Jan Mayen har de samme trinnene, så alt
  over 1000 meter på Beerenberg er ett trinn. Modellen har høyden til isen
  og ikke til grunnen under.
- **Isbreene** er flatene i Norsk Polarinstitutts kart: S1000 for Svalbard,
  forenklet til omtrent 350 meter, og J50 for Jan Mayen, forenklet til 60.
  Flekker og hull under ti slike ruter er tatt bort.
- **Veiene** er dem kartene har: rundt 100 km på Svalbard, ved Longyearbyen,
  Barentsburg, Ny-Ålesund og Sveagruva, fra S250, og 20 km på Jan Mayen, fra
  J50. Alle er hovedveier, for det finnes ingen andre. På kartet over hele
  Svalbard er de knapt synlige før en går nær.
- **Innsjøene og elvene** på Svalbard er fra S1000. Jan Mayen har innsjøene i
  J50, men ikke elvene: der er det bare bekker, og 450 av dem. Innsjøene
  kartet merker som tørre er ikke med, unntatt Sørlaguna, som er skåret ut
  av øya.
- **Det er ingen skog der,** og kartene har ikke tettbebyggelse som flater.

## Mot kyst og vann

- **Lagene klippes mot landet på kartet.** De tre kartene over Norge har hver
  sin kystlinje, og lagene klippes mot det som er land på alle tre.
- **Innsjøer og isbreer med navn er holdt utenfor høyde, skog og
  tettbebyggelse i Norge.** De er flater det spørres om på naturkartet, og
  står klart fram der. På de andre kartene over Norge fyller laget med
  innsjøer de første, og breene blir lyse felt i fjellet.
- **Nabolandene på kartene over Norge har ikke terreng.**

## Bykartene

Kartene over bydelene i `norge-bydeler` har egne lag, for lagene til Norge er
for grove til en by. De står i `norge-bydeler.json`, med ett sett per by.

- **Skog, tettbebyggelse og veier** er Kartverkets N250, kartet i målestokk
  1:250 000. Skogen er forenklet til omtrent 40 meter, og holt og lysninger
  under 0,1 km² er tatt bort. Veiene deles som i Norge.
- **Høyden** er ETOPO 2022 med 15 buesekunder, jevnet ut til 200 meter og
  delt ved 100, 200, 300 og 500 meter over havet. Modellen har et punkt per
  230 til 460 meter, så høydene er grove i en by.
- **Innsjøene** er fra N250, både de naturlige og de regulerte, fra 0,02 km².
  **Elvene** er alle hovedelvene i elvenettet til NVE, som Akerselva og Alna.
  N250 har hver bekk, og det ble for mye.
- **Lagene dekker kommunen,** også delene det ikke spørres om, som Marka.
  Nabokommunene har ikke terreng. Vannet og veiene går over hele kartet, for
  mange av elvene og innsjøene ligger på kommunegrensen.
- **Tettbebyggelsen dekker det meste av en by.** Laget er slått av til
  vanlig, som på de andre kartene.

## USA

Kartet over delstatene i `usa` har egne lag i `usa.json`, laget på samme måte
som lagene til verdensdelene: høyde fra ETOPO 2022 med 60 buesekunder, og
innsjøer, elver, byflater og veier fra Natural Earth.

- **Like fint som Europa.** Høydemodellen jevnes ut til 3 km, for spilleren
  går nær de små delstatene i nordøst.
- **Trinnene er 500, 1000, 2000 og 3000 meter.** Bare noen få topper i USA
  når 4000 meter, så det øverste trinnet er senket til 3000 og viser Rocky
  Mountains, Sierra Nevada og Alaska Range.
- **Lagene dekker delstatene.** Canada, Mexico og de andre landene rundt har
  ikke terreng, og veiene og elvene slutter ved grensen. De store innsjøene i
  Canada er likevel med, for de er skåret ut av landet.
