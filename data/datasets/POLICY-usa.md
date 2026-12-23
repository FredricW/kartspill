# Valg i brettet med delstatene i USA

Valgene ligger som data i `usa.json`. Denne filen forklarer dem.

## Egen pakke

Delstatene er pakken `usa`, og ikke et nytt kart i `verden`.

- **En pakke har ett lag med enheter**, og i `verden` er det landene.
  Delstatene er ikke en gruppering av land, så de kan ikke være et nivå der.
- **Navnene har en annen kilde.** Landene får navn fra CLDR, og delstatene fra
  kartkilden.
- **Web-versjonen henter pakken først når brettet spilles**, så verdenskartet
  blir ikke tyngre av den.

## Hvilke delstater det spørres om

De 50 delstatene. Washington D.C. tegnes og har navn, men er et
forbundsdistrikt og ikke en delstat, så det spørres ikke om det. Det er også
13 km bredt og ville vært en ring oppå Maryland.

Puerto Rico og de andre territoriene er ikke delstater. De ligger utenfor
kartet eller er bakgrunn.

## Flater

- **Kilden** er Natural Earths lag for delstater og provinser i målestokk
  1:10 mill. (`ne_10m_admin_1_states_provinces_lakes`), i utgaven der de
  store innsjøene er skåret ut. Uten det går Michigan, Wisconsin og Ohio ut i
  De store sjøene og er ikke til å kjenne igjen. Filen er merket versjon
  5.1.1 og er den som følger med Natural Earth 5.1.2. Natural Earth er
  offentlig eiendom.
- **Landene rundt** er bakgrunn det ikke kan trykkes på: Canada, Mexico,
  Mellom-Amerika, Karibia og Russland lengst i øst. De kommer fra samme lag,
  så grensen mot Canada og Mexico er den samme på begge sider, og innsjøene
  er skåret ut der også.
- **Øyer under 4 km² er fjernet**, og flatene er forenklet til omtrent
  1,5 km. De ubebodde øyene nordvest i Hawaii forsvinner dermed, mens alle
  de åtte store er med.

## Alaska og Hawaii

Begge ligger der de ligger på kloden. Kartet har projeksjonen til «US
National Atlas», en flatetro asimutalprojeksjon med sentrum i 45° nord og
100° vest, som er laget for å vise alle de 50 delstatene sammen. Aleutene er
med helt ut, også øyene vest for datolinjen.

Alternativet er å krympe Alaska og flytte den og Hawaii inn i rammer under
California og Texas, slik amerikanske kart ofte gjør. Begge ble bygd og
sett på før valget.

- **Riktig plass koster lesbarhet.** Kartet blir 8300 km bredt fra Hawaii til
  Maine, og mye av det er hav og Canada. På en telefon er de 48 delstatene
  som henger sammen, omtrent halvparten så store som med rammer.
- **Rammer lærer bort noe galt.** Spillet handler om hvor ting ligger, og med
  rammer ligger Alaska som en øy utenfor Mexico, i en tredel av sin egen
  størrelse. Lengde- og breddegradene spillet tegner, går rett gjennom
  rammene og sier at Alaska ligger på 30° nord.
- **Rammer må følges opp i resten av spillet.** Terrenglagene måtte flyttes
  og krympes på samme måte. Nålemodusen måler avstand på kloden gjennom
  projeksjonen, så et brett med delstatshovedsteder ville målt feil til
  Juneau og Honolulu.
- **Zoom tar igjen det meste.** Kameraet blir stående der spilleren setter
  det, så ett knip inn på de 48 holder for resten av runden. Brettet
  «Nord-Amerika» i `verden` er like tett og spilles på samme måte.

## Små delstater

Ingen har egne regler. Spillet gir en ring å trykke på til alt som er under
16 punkter på skjermen, og ringene forsvinner når spilleren går nærmere. På
en telefon som viser hele brettet, gjelder det ni delstater: Hawaii,
Vermont, New Hampshire, Massachusetts, Rhode Island, Connecticut, New
Jersey, Delaware og Maryland. De åtte i nordøst ligger så tett at ringene
dekker hverandre, og der må spilleren zoome, slik som blant småstatene i
Europa.

## Navn

Kilden har de engelske navnene, og de er også de norske for nesten alle.

- **Fire har norsk form:** Nord-Dakota, Sør-Dakota, Nord-Carolina og
  Sør-Carolina. Språkrådet sidestiller norsk og engelsk form i listen over
  utenlandske stedsnavn og bruker selv den norske.
- **West Virginia heter det samme på norsk.** Språkrådet har bare den
  engelske formen. Store norske leksikon og Wikipedia skriver Vest-Virginia,
  og det godtas som svar.
- **Begge språk godtas alltid**, så «North Dakota» er riktig også når spillet
  står på norsk. Bindestrek, mellomrom og store bokstaver teller ikke.
- **Andre skrivemåter som godtas:** «Kalifornia», og «Washington State» for
  delstaten Washington.
- **Postforkortelsene godtas ikke.** «MA», «MI», «MO» og «MS» er noe annet å
  kunne enn navnene.

## Tall

- **Folketallet** er anslaget fra U.S. Census Bureau per 1. juli 2025
  (Vintage 2025), rundet til tre sifre.
- **Arealet** er flaten på kartet før den forenkles, rundet til tre sifre.
  Det er land og innsjøer, men ikke De store sjøene og ikke hav. Offisielle
  tall for totalt areal tar med begge deler og er derfor høyere: Michigan
  har 152 000 km² her og 250 000 km² hos Census Bureau.
- **Hovedstaden** er den Natural Earth merker som hovedstad i delstaten.

## På forsiden

Flisen «Delstater i USA» står sist i seksjonen «Verden», etter Land,
Hovedsteder og Flagg. Temaet har ett brett, så flisen åpner arket med modus
og start direkte. Når et land til får delstatene sine, blir tittelen
«Delstater» og flisen åpner en side med ett brett per land.

## Flere land

Laget fra Natural Earth har første forvaltningsnivå i alle land, så tyske
delstater, svenske län og kanadiske provinser kan bygges på samme måte.
Funksjonen `delstater` i `tools/pipeline/build.sh` tar kartet, landkoden og
forenklingen. Et nytt land trenger:

1. en linje i `projeksjon` og `utsnitt` i `build.sh`, og et kall til
   `delstater`,
2. en definisjon i denne mappen med navn, skrivemåter og brettet,
3. pakken i `justfile`, `crates/kart-app/build.rs` og
   `crates/kart-tools/src/screen.rs`.

Nivået må hete `delstat` for at brettet skal havne under samme flis. Et nivå
med et annet navn, som `lan`, trenger et eget tema i `kart-ui::home`.
