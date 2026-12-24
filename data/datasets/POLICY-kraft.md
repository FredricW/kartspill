# Valg i kraftbrettene

Brettene spør om vannkraftverkene og vindkraftverkene i Norge, med
kraftnettet tegnet på kartet. Reglene ligger som data i `kraft.json`, og
`tools/pipeline/kraft.py` lager kraftverkene og nettet. Denne filen forklarer
valgene.

## Kilder

Alt er fra karttjenesten til NVE, hentet 24. desember 2026:

- **Vannkraft, utbygd og ikke utbygd** (NLOD 1.0): navn, sted, effekt,
  fallhøyde og året kraftverket kom i drift.
- **Vindkraftverk** (NLOD 2.0): navn, sted, effekt i drift, antall turbiner og
  datoen for den første driften.
- **Nettanlegg utbygd** (NLOD 1.0): kraftledninger og sjøkabler med
  nettnivå og spenning.

Tjenesten gir høyst 2000 rader per svar. `kraft.py` stopper hvis et svar ikke
har alle radene.

## Hvilke kraftverk det spørres om

- **Brettene over hele landet har de store**: vannkraftverk på minst 100 MW
  (81) og vindkraftverk på minst 10 MW (54).
- **Brettene per fylke har alle kraftverk i drift**, både vannkraft og
  vindkraft og helt ned til dem på noen få kilowatt: 1831 til sammen. Vestland
  har flest med 504. Oslo har bare ett og får ikke noe brett.
- **Effekten er den NVE fører som høyeste ytelse.** For vindkraft er det
  effekten som er i drift, og ikke den det er gitt konsesjon til. Noen få små
  mangler effekten. De får ingen plass på brettet.
- **Pumper er ikke med.** NVE fører dem sammen med kraftverkene, men de løfter
  vann til et magasin og lager ikke strøm. Pumpekraftverk, som Saurdal, gjør
  begge deler og er med.
- **Ett kraftverk, ett punkt.** NVE fører noen kraftverk med én rad per
  bygning, som Vamma og Nedre Røssåga. Radene har samme nummer, og den første
  gir stedet.
- **Kraftverk nærmere hverandre enn 200 meter er slått sammen**, for de kan
  ikke skilles på kartet. Navnet er det navnene har felles, som «Suldal» for
  Suldal I og II, eller begge, som «Nea/Tya». `merge` i `kraft.json` slår
  sammen noen til. Effekten er summen, og året er det eldste. Fallhøyden er
  utelatt når ikke én av delene står for nesten hele effekten. Navnet på hver
  del godtas som svar.
- **Lysebotn I er bare med på fylkesbrettet** (`local`). Det ligger 1,7 km fra
  Lysebotn II og heter nesten det samme.
- **To kraftverk på et brett over hele landet ligger minst halvannen kilometer
  fra hverandre.** Bygget stopper hvis nye data bryter regelen.
- **Fylket er det kartet viser.** Mange kraftverk ligger i fjæra, og
  kystlinjen på kartet er forenklet. De som havner i sjøen, er flyttet inn på
  land. Linvasselv og Sylsjø ligger i Sverige og er ikke med, og heller ikke
  Zephyros, som er en turbin til havs.

## Navn

Navnet er NVEs. `rename` retter dem som er skrevet for et register, som
«Fellesanlegget Kykkelsrud-Fossumfoss», og `alt` gir andre svar som godtas.

Kraftverk i samme fylke har ulike navn. Heter et vindkraftverk det samme som
et vannkraftverk, får det slaget i navnet, som «Tonstad vindkraftverk».
Ellers står kommunen bak, som «Langvatn (Rana)», og effekten når også
kommunen er den samme.

## Fakta

Når svaret er gitt, står effekten, plassen på brettet, antall turbiner eller
fallhøyden, året det kom i drift, og kommunen og fylket. Året er NVEs, og er
som regel da det første anlegget åpnet. Vamma har 1915, selv om det nyeste
aggregatet er mye yngre.

## Kraftnettet

- **Transmisjonsnettet**, altså det NVE fører på nettnivå 1. Det er
  ledningene på 300 og 420 kV, og 132 kV der det er den høyeste spenningen,
  som i Øst-Finnmark. Med bare 300 kV og oppover stopper nettet i
  Vest-Finnmark.
- **Regionalnettet er ikke med.** Det er mye tettere og ville dekket kartet.
- **Utenlandskablene mangler.** NVE har ikke NordLink, North Sea Link og de
  andre som egne sjøkabler, bare ledningene på land. Også noen fjordspenn og
  kabler mangler, så nettet har små hull.
- **Nettet er et terrenglag**, så de tre kartene over Norge deler det. Det har
  sin egen bryter i innstillingene og er av til vanlig. Kraftbrettene viser
  det uansett.
- **Streken er stiplet** i sin egen farge. Jernbanen har sviller og veiene er
  hele, så de tre kan skilles uten fargene.

## Brettene

- **De største vannkraftverkene (40).**
- **Vannkraftverk fra 100 MW (81).**
- **Vindkraftverk (54).**
- **Alle kraftverk per fylke (14 brett).**

Temaet heter «Kraft» og står foran «Jernbane» i seksjonen «Norge».

## Filteret

På temasiden velger spilleren hvor stort et kraftverk må være for å være med,
fra alle til 500 MW. Valget huskes og gjelder alle brettene i temaet.

- **Trinnene dobles omtrent**, for kraftverkene går fra noen få kilowatt til
  over tusen megawatt.
- **Runden spilles på et mindre brett.** Kraftverk som er for små, har ingen
  prikk på kartet, er ikke blant svarene og teller ikke i plassen på brettet.
- **Et brett med færre enn fire kraftverk igjen** står ikke på siden.
- **Hver grense har sin egen rekord** på brettene den snevrer inn.
- **Kraftverkene uten kjent effekt** er bare med når alle er det.

## Det som ikke er med

- **Kraftledningene som quiz.** De har ikke kjente navn. NVE har endepunktene,
  som «Sima - Samnanger», eller koder, så et slikt brett krever et utvalg og
  navn laget for hånd.
- **Varmekraftverk, solkraftverk og havvind.**
- **Dammer, magasiner og transformatorstasjoner.**
