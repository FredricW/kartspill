# Valg i jernbanebrettene

Brettene spør om jernbanelinjene og jernbanestasjonene i Norge. Reglene
ligger som data i `baner.json`, og `tools/pipeline/baner.py` setter banene
og stasjonene sammen. Denne filen forklarer valgene.

## Kilder

- **Bane NOR, «Jernbane – Banenettverk»** (NLOD 1.0), utgaven fra 6. mars
  2025. Den har sporene med navnet på banen og om den er i drift, og alle
  stasjoner og holdeplasser som har funnes, med sted og bane.
- **Entur, rutedata for Norge** (NLOD), hentet 13. desember 2026. De sier
  hvor togene stopper.
- Kartverkets N1000 har også jernbane og 176 stasjoner, men sporene har
  ikke navn og stasjonene er et utvalg til et kart i målestokk 1:1 mill.
  N1000 er ikke brukt.

## Hvilke baner som tegnes

- **Sporene i drift**, altså dem Bane NOR fører med status «i drift». Det er
  banene med persontog og godsbanene, som Solørbanen og Roa–Hønefossbanen.
- **Nedlagte baner og museumsbaner er ikke med.** Bane NOR har dem (blant
  annet Krøderbanen, Setesdalsbanen, Thamshavnbanen, Rjukanbanen,
  Flekkefjordbanen, Valdresbanen, Namsosbanen og det meste av
  Numedalsbanen), men det går ikke tog i rute der, og brettene handler om
  jernbanen det går an å reise med. De kan bli et eget brett med streker
  senere.
- **Baner som er planlagt eller under bygging er ikke med.** Unntaket er
  Nykirke–Barkåker på Vestfoldbanen, som står som planlagt i filen.
  Rutedataene har tog som stopper på Horten stasjon på den strekningen, så
  den er åpnet siden. Den gamle traseen forbi Skoppum står fortsatt som i
  drift i filen, så begge tegnes til Bane NOR gir ut en ny utgave.
- **T-bane, trikk og bybane er ikke med.** Kilden har bare jernbane.
- **Banene er et terrenglag**, så de tre kartene over Norge deler dem. Se
  `data/terrain/POLICY-terreng.md`. På brettene her vises de alltid, også i
  «Plasser». Der skal spilleren treffe stasjonen langs sporet.

## Hvilke stasjoner det spørres om

- **Stasjonene togene stopper på:** dem som har minst ett tog i rutedataene
  og ligger nærmere enn 500 meter fra en stasjon med samme navn hos Bane
  NOR. Det gir 336 stasjoner og holdeplasser.
- **Bane NOR alene holder ikke.** 29 holdeplasser står som åpne for
  persontrafikk i nettverket uten at noe tog stopper der, blant annet alle
  på Numedalsbanen og Brevikbanen. De er ikke med.
- **Ofotbanen er tatt med etter en liste.** Rutedataene til Entur har ingen
  tog til Narvik. Narvik, Rombak, Katterat, Søsterbekk og Bjørnfjell er
  stasjonene Bane NOR har som åpne for persontrafikk der.
- **Horten er ny.** Stasjonen står ikke i filen fra Bane NOR og får stedet
  sitt fra Entur. Ranheim står i filen som kryssingsspor, men togene
  stopper der.
- **Buss for tog teller ikke.** En holdeplass der bare bussen stopper, er
  ingen stasjon.
- **Stedet er Bane NORs**, som ligger på sporet som tegnes. En test i
  `kart-app` stopper bygget hvis en stasjon ligger mer enn 250 meter fra det.

## Navn

Navnet er det de reisende ser hos Entur, uten «stasjon» til slutt: Oslo S,
Trondheim S, Oslo lufthavn. Der Bane NOR kaller stasjonen noe annet, godtas
det navnet også som svar: Gardermoen, Værnes, Trondheim, Sandnes (for
Sandnes sentrum), Bondivatn (for Bondivann) og Notodden kollektivterminal.

## Hvilken bane en stasjon ligger på

Når svaret er gitt, står banene der andre steder har fylket. De deler også
stasjonene på brettene per bane.

- **Banen er den Bane NOR fører stasjonen under,** og andre baner med spor
  nærmere enn 60 meter. Inndelingen er Bane NORs: Bergensbanen går fra
  Hønefoss og Dovrebanen fra Eidsvoll.
- **Der baner møtes, begynner den ene ofte et stykke utenfor stasjonen.**
  `also` i `baner.json` legger slike baner til knutepunktet, som
  Raumabanen på Dombås og Rørosbanen på Hamar. Bygget stopper hvis banen
  ligger mer enn 5 km unna.
- **Sørlandsbanen regnes fra Drammen**, slik banen vanligvis regnes, så
  Gulskogen ligger på den. I nettverksfilen begynner den en kilometer vest
  for Gulskogen, og sporet fra Drammen står under Drammenbanen.
- **Nationaltheatret ligger på Drammenbanen**, og Oslo S er med på den.
  Nettverksfilen fører sporet fra Oslo S til vest for Nationaltheatret
  under Hovedbanen.
- **Baner som følger en eldre bane** (Askerbanen, Follobanen og
  Gardermobanen) har bare stasjonene Bane NOR fører under dem, og dem
  listen legger til. Ellers ville Gardermobanen fått stasjonene den går
  forbi på Hovedbanen. Godsspor og forbindelsesspor i byene gir ingen
  stasjon en bane til.

## Hvilke baner det spørres om

Brettet «Banene» spør om 21 baner. Spilleren trykker på banen eller velger
navnet på den som er uthevet.

- **Banene togene stopper langs:** dem som har minst tre stasjoner med tog
  og er minst 10 km lange. Med bare de to stasjonene i endene sier ikke
  dataene om toget går der. Det holder godsbanene utenfor, som Solørbanen og
  Roa–Hønefossbanen, og de korte sporene i byene.
- **Randsfjordbanen er med**, selv om den har for få stasjoner til et eget
  stasjonsbrett. Togene stopper på Vikersund, mellom Hokksund og Hønefoss.
- **Askerbanen er holdt utenfor** (`unasked` i `baner.json`). Den følger
  Drammenbanen fra Lysaker til Asker, og de to kan ikke skilles på kartet. Follobanen går på samme måte langs Østfoldbanen og faller ut på
  regelen, for den har ingen stasjoner mellom Oslo S og Ski.
- **Inndelingen er Bane NORs.** En bane er sporene Bane NOR fører under
  navnet, og de korte forbindelsessporene som fører til den. Bergensbanen
  går fra Hønefoss, Dovrebanen fra Eidsvoll og Sørlandsbanen fra vest for
  Gulskogen. På stasjonsbrettene regnes Sørlandsbanen fra Drammen, se over.
  På kartet er forskjellen noen få kilometer.
- **Hull i en bane skjøtes.** Bane NOR fører hvert spor under én bane, så
  der to baner deler spor får den ene et hull. Hovedbanen mangler 2,3 km ved
  Kløfta, der sporet står under Gardermobanen. Hullet fylles med den
  korteste veien langs sporene som ligger der, så banen tegnes hel. Lengden
  regnes uten skjøtene.
- **Vestfoldbanen har både ny og gammel trasé** mellom Nykirke og Barkåker,
  som terrenglaget (`part_of` i `baner.json`).
- **Lengden er sporet Bane NOR fører under navnet til banen**, uten
  forbindelsessporene: Bergensbanen blir 371 km, Raumabanen 114 km og
  Nordlandsbanen 726 km. Vestfoldbanen står med lengden langs den gamle
  traseen.
- **Navnene er Bane NORs**, også på engelsk. «Flåmsbanen», «Vestre linje»
  og «Østre linje» godtas som svar.
- **Bare banene det spørres om tegnes** på dette brettet, så alt spilleren
  ser, kan være svaret. Jernbanen i terrenglaget, med godsbanene, vises når
  den er slått på i innstillingene.
- **Korte baner får en ring** der de er for små til å treffe, som små
  kommuner. Flere av dem ligger tett rundt Oslo, og spilleren må gå nærmere
  for å skille dem.

## Brettene

- **Banene (21).** Se over.
- **Byer og knutepunkter (62).** Stasjonen i hver by på kartet, altså den
  nærmeste innen 2,5 km fra sentrum av en by i N1000 (39). Stasjonene der to
  baner møtes (21), uten å regne banene som følger en eldre bane. Og de to
  endestasjonene som ikke alt er med: Flåm og Spikkestad.
- **Alle stasjoner (336).**
- **Stasjoner per bane (20 brett).** Ett brett for hver bane med minst fire
  stasjoner. Et knutepunkt er med på alle banene sine. Askerbanen,
  Follobanen, Randsfjordbanen, Roa–Hønefossbanen, Solørbanen,
  Stavne–Leangenbanen og Tinnosbanen har for få stasjoner til en runde.

## På forsiden

Temaet heter «Jernbane» og står nest sist i seksjonen «Norge», ved siden av
«Vei». Flisen teller brett. «Banene» står først, og sier «baner». De andre
brettene sier «stasjoner». «Plasser» finnes i temaet for stasjonenes
skyld. Brettet med banene spilles som «Finn» når «Plasser» er valgt, som
brett med flater gjør.

## Det som ikke er med

- **Godsbanene, museumsbanene og de nedlagte banene** kan ikke spørres om.
- **Endestasjonene til en bane** står ikke i svaret, bare lengden.
- **Rekkefølgen langs banen.** Spørsmålene kommer i tilfeldig rekkefølge,
  som på alle brett.
- **Tall om stasjonene**, som reisende per år, høyde over havet eller
  avstand fra Oslo.
