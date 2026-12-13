# Valg i bydelsbrettene

Valgene ligger som data i `norge-bydeler.json`. Denne filen forklarer dem.

## Hvilke byer

Oslo, Bergen og Stavanger. Bydelene er SSBs standard for bydelsinndeling
(klassifikasjon 103), som bare har de fire største byene. Trondheim er ikke
med, fordi byen har fire bydeler, og det er for få til en runde. Andre byer
har ingen bydeler i en felles kilde.

## Hvilke bydeler det spørres om

- **Oslo:** de 15 bydelene. Sentrum og Marka står i SSBs standard og tegnes,
  men de er ikke bydeler og det spørres ikke om dem. Marka er to tredeler av
  kommunen, så kartet rammer inn byen uten den.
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

## Tall

Folketallet er SSBs tabell 10826 per 1. januar. Arealet er land og ferskvann,
målt i kartet før det forenkles.

## Navn

Navnene er SSBs. «Løkka» godtas for Grünerløkka, «Sankt Hanshaugen» for
St. Hanshaugen, og «Eiganes» eller «Våland» alene for Eiganes og Våland.
