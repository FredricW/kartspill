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

- **Vannkraftverk i drift på minst 100 MW** (78). NVE har nesten 1900
  vannkraftverk, og de fleste er små og lite kjent utenfor bygda.
- **Vindkraftverk i drift på minst 10 MW** (54). Det holder enkeltturbinene
  utenfor.
- **Effekten er den NVE fører som høyeste ytelse.** For vindkraft er det
  effekten som er i drift, og ikke den det er gitt konsesjon til.
- **Ett kraftverk, ett punkt.** NVE fører noen kraftverk med én rad per
  bygning, som Vamma og Nedre Røssåga. Radene har samme nummer, og den første
  gir stedet.
- **Kraftverk på samme sted er slått sammen** (`merge` i `kraft.json`). Sima er
  Sy-Sima og Lang-Sima, som ligger 100 meter fra hverandre. Det samme gjelder
  Suldal, Matre, Holen, Hol 1 og Valsneset. Effekten er summen, og året er det
  eldste. Delene har ulik fallhøyde, så den er utelatt.
- **Lysebotn I er holdt utenfor** (`skip`). Det ligger 1,7 km fra
  Lysebotn II og heter nesten det samme, så de to kan ikke skilles på kartet.
- **To kraftverk på samme brett ligger minst halvannen kilometer fra
  hverandre.** Bygget stopper hvis nye data bryter regelen.

## Navn

Navnet er NVEs. `rename` retter dem som er skrevet for et register, som
«Fellesanlegget Kykkelsrud-Fossumfoss», og `alt` gir andre svar som godtas.
Tonstad er både et vannkraftverk og et vindkraftverk, men de står på hvert
sitt brett.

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
- **Vannkraftverk fra 100 MW (78).**
- **Vindkraftverk (54).**

Temaet heter «Kraft» og står foran «Jernbane» i seksjonen «Norge».

## Det som ikke er med

- **Kraftledningene som quiz.** De har ikke kjente navn. NVE har endepunktene,
  som «Sima - Samnanger», eller koder, så et slikt brett krever et utvalg og
  navn laget for hånd.
- **Varmekraftverk, solkraftverk og havvind.**
- **Dammer, magasiner og transformatorstasjoner.**
