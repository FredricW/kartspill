# Valg i bydelsbrettene

Valgene ligger som data i `norge-bydeler.json`. Denne filen forklarer dem.

## Hvilke byer

Oslo, Bergen og Stavanger. Bydelene er SSBs standard for bydelsinndeling
(klassifikasjon 103), som bare har de fire største byene. Trondheim er ikke
med, fordi byen har fire bydeler, og det er for få til en runde. Andre byer
har ingen bydeler i en felles kilde. Ålesund er med likevel, med områder vi har
satt sammen selv. Se «Ålesund» under.

## Hvilke bydeler det spørres om

- **Oslo:** de 15 bydelene. Sentrum og Marka står i SSBs standard og tegnes,
  men de er ikke bydeler og det spørres ikke om dem. Marka er to tredeler av
  kommunen, så kartet rammer inn byen uten den.
- **Oslo fra 2028:** de åtte bydelene byen får 1. januar 2028, som et eget
  brett ved siden av dagens. Se «Oslo fra 2028» under.
- **Bergen:** alle åtte.
- **Stavanger:** de sju i byen. Finnøy og Rennesøy ble kommunedeler da
  kommunene ble slått sammen i 2020. De er med i pakken, men det spørres ikke
  om dem, for øyene er tre ganger så store som byen og ville gjort bydelene
  små på kartet. Stavanger kommune kaller alle ni for kommunedeler.

## Flater

- **Grensene** er Kartverkets grunnkretser, slått sammen etter SSBs tabell
  over hvilken bydel hver grunnkrets hører til. Hver årgang av grunnkretsene
  har sin egen tabell, og nummeret står i `tools/pipeline/bydeler.py`.
- **Kystlinjen** er havflaten i N250, Kartverkets kart i målestokk
  1:250 000. N1000, som resten av Norge bruker, er for grovt til et kart
  over én by. Holmer under fem mål er ikke med.
- **Nabokommunene** er bakgrunn det ikke kan trykkes på. De er også
  grunnkretser, så grensen mot byen er den samme på begge sider.
- **Hvert kart har sin egen projeksjon** med sentrum i byen, så nord er opp.
  I UTM-sone 33, som Norgeskartet bruker, ligger Bergen og Stavanger åtte
  grader på skrå.

## Oslo fra 2028

Bystyret vedtok bydelsreformen 17. juni 2026 og navnene 21. oktober 2026.
Fra 1. januar 2028 har Oslo åtte bydeler i stedet for 15: Vestre Aker, Gamle
Aker, Gamle Oslo, Frysja, Hovin, Øvre Groruddalen, Østensjø og Nordstrand.

- **Et eget kart og et eget brett.** `oslo-2028` er de samme grunnkretsene
  som `oslo`, slått sammen på en annen måte. Brettet ligger ved siden av
  dagens, så de nye bydelene kan øves på før de gjelder. Når appen velger
  utgave etter dato (kapittel 5 i planen), blir dette Oslo-kartet i utgaven
  for 2028.
- **Kilden er koblingstabellen fra Oslo kommune**, som sier hvilken ny bydel
  hver grunnkrets hører til. SSB har ikke de nye bydelene ennå. Adressen til
  tabellen står i `tools/pipeline/bydeler.py`.
- **Elleve grunnkretser deles av en ny grense.** Tabellen legger hver av dem
  hel i bydelen der flest bor, og kartet gjør det samme. Grensen ligger
  derfor noen kvartaler feil, blant annet ved Oslo S, på Skøyen, på
  Etterstad og ved Alnabru. Arealet til en bydel avviker med opptil en halv
  kvadratkilometer fra kommunens kart. Kommunen har grensene i et kart på
  nett, men uten lisens, så de er ikke brukt.
- **Grensene er foreløpige** til de trer i kraft, og kommunen legger ut en ny
  tabell når de endres. Da bygges kartet på nytt.
- **Sentrum er borte.** Kretsene i dagens Sentrum går til Gamle Aker.
  Området ved Oslo S og Vaterland går til Gamle Oslo i vedtaket, men ligger
  i kretser som er delt og står derfor i Gamle Aker på kartet.
- **Marka er som før:** det samme området, tegnet, men ikke spurt om. Den
  er én enhet på begge kartene.
- **Kodene er våre egne**, `oslo-2028-01` til `oslo-2028-08`, etter numrene
  kommunen bruker. De offisielle kodene er ikke fastsatt, og SSBs koder for
  dagens bydeler bruker de samme numrene på andre bydeler. Fire navn går
  også igjen med nye grenser: Vestre Aker, Gamle Oslo, Østensjø og
  Nordstrand. De er nye enheter og begynner uten fremdrift.

## Ålesund

Ålesund har ingen bydeler hos SSB. Delområdene til SSB er for grove, for Moa
forsvinner i Spjelkavik og Vegsund i Blindheim, og grunnkretsene er for mange
og for små. Brettet har derfor 21 områder satt sammen av hele grunnkretser, og
de står i `byomrader.json`.

- **Inndelingen er vår egen.** Grensene følger grunnkretsene, men hvilke
  kretser som hører sammen, er et skjønn. Brettet heter «Områder i Ålesund» og
  ikke «Bydeler», og spillet kaller dem områder. Det gjelder alle brett med
  en id som begynner på `omrader-`.
- **Navnene** følger stort sett navnet på kretsen eller stedet i
  stedsnavnregisteret. Vegsund har med øyene Tørla og Humla, og Ellingsøya har
  med øyene i Ellingsøyfjorden.
- **Kartet går fra Hessa til Emblem.** Skodje, Ørskog og Sandøy er med i
  kommunen, men tegnes som bakgrunn på linje med nabokommunene. Ellers ville
  byen blitt for liten på kartet.
- **Kodene er våre egne**, `alesund-` og navnet. Fremdriften til spilleren
  henger på dem, så de endres ikke når et navn rettes.

En by til legges inn i `byomrader.json`, i `build.sh` (projeksjonen, `bydeler`
og `terreng_bydeler`) og i `norge-bydeler.json` både her og i `data/terrain`.

## Tall

Folketallet er SSBs tabell 10826 per 1. januar. Arealet er land og ferskvann,
målt i kartet før det forenkles.

Bydelene fra 2028 har folketallet i dagens grunnkretser (SSBs tabell 04317),
lagt sammen per ny bydel. I de elleve kretsene som deles, fordeles folk med
andelene i koblingstabellen. Folketallet gjelder derfor bydelen slik den er
vedtatt, mens arealet er flaten på kartet.

Områdene i Ålesund har folketallet i grunnkretsene sine, fra den samme
tabellen.

## Navn

Navnene er SSBs, og Oslo kommunes for bydelene fra 2028. «Løkka» godtas for Grünerløkka, «Sankt Hanshaugen» for
St. Hanshaugen, «Eiganes» eller «Våland» alene for Eiganes og Våland, og «Groruddalen» for
Øvre Groruddalen.
