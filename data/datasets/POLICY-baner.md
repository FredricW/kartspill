# Valg i jernbanebrettene

Brettene spør om jernbanestasjonene i Norge, med banene tegnet på kartet.
Reglene ligger som data i `baner.json`, og `tools/pipeline/baner.py` setter
stasjonene sammen. Denne filen forklarer valgene.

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
  jernbanen det går an å reise med. De passer bedre som egne enheter hvis banene selv blir noe det
  kan spørres om.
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

## Brettene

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
«Vei». Flisen teller brett. Brettene sier «stasjoner», for det er dem det
spørres om.

## Det som ikke er med

- **Banene selv kan ikke spørres om.** En bane er en strek, og kartpakken
  har bare flater og steder. Brettene per bane lærer bort hvor hver bane
  går gjennom stasjonene på den.
- **Rekkefølgen langs banen.** Spørsmålene kommer i tilfeldig rekkefølge,
  som på alle brett.
- **Tall om stasjonene**, som reisende per år, høyde over havet eller
  avstand fra Oslo.
