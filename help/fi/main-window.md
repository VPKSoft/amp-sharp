# Pääikkuna

![Pääikkuna](images/main-window.png)

## Toisto

Painikkeet vasemmalta oikealle:

- **Edellinen kappale** palaa aiemmin soitettuun kappaleeseen.
- **Toista** tai **Tauko**.
- **Seuraava kappale** toistaa jonon seuraavan kappaleen. Jos jono on tyhjä, seuraava tulee albumista.
- **Näytä jono** näyttää listassa vain jonossa olevat kappaleet soittojärjestyksessä.
- **Satunnaistoisto** valitsee kappaleet satunnaisesti. [Asetuksissa](preferences.md) päätät, mitä kappaleita suositaan.
- **Pinojono** jatkaa jonoa loputtomiin. Katso [Jonot](queues.md).

Napsauta toistettavan kappaleen nimeä, niin se näkyy listassa. Aika kertoo, paljonko kappaletta on jäljellä. Kansikuva näkyy, jos kappaleella on sellainen, ja se suurenee napsauttamalla.

## Äänenvoimakkuus ja arvosana

- Kaiuttimen vieressä on amp#:n äänenvoimakkuus.
- Nuotin vieressä on vain toistettavan kappaleen äänenvoimakkuus. Käytä sitä, jos kappale on muita hiljaisempi tai kovempi. Se muistetaan.
- Tähdet ovat toistettavan kappaleen arvosana. Saman arvosanan napsauttaminen uudelleen poistaa sen.

Pidä <kbd>Ctrl</kbd> (macOS:ssä <kbd>⌘</kbd>) pohjassa, kun muutat kappaleen äänenvoimakkuutta tai arvosanaa, niin muutos koskee valittuja kappaleita eikä toistettavaa.

## Haku

Ala kirjoittaa, niin listassa näkyvät hakua vastaavat kappaleet. Kaikkien sanojen on löydyttävä, mutta järjestyksellä ei ole väliä. Sanoja haetaan nimistä, tunnisteista, sanoituksista ja tiedostojen nimistä. <kbd>Esc</kbd> tyhjentää haun.

Voit hakea myös vuodella tai tiedoston luontipäivällä:

| Haku | Löytää |
|---|---|
| `abba gold` | Kappaleet, joissa on molemmat sanat |
| `y:1990` | Vuoden 1990 kappaleet |
| `y:>=1990&<2000` | 1990-luvun kappaleet |
| `>2024-12-31` | Vuoden 2024 jälkeen luodut tiedostot |
| `>=1.1.2024&<1.2.2024` | Tammikuussa 2024 luodut tiedostot |

Kun et ole käyttänyt amp#:ia 30 sekuntiin, listassa näkyy toistettava kappale, vaikka haku piilottaisi sen. Haku tulee takaisin, kun palaat.

## Kappalelista

- Toista kappale kaksoisnapsauttamalla sitä tai painamalla <kbd>Enter</kbd>.
- Valitse useita kappaleita <kbd>Ctrl</kbd>- tai <kbd>Shift</kbd>-näppäimen avulla.
- Järjestä lista arvosanan mukaan napsauttamalla otsikkoa **Arvosana**. Kolmas napsautus palauttaa tavallisen järjestyksen.
- Vaihda sarakkeiden järjestystä vetämällä niiden otsikoita.
- Sarakkeet **Q** ja **\*** kertovat sijan jonossa ja vaihtoehtoisessa jonossa.
- <kbd>F2</kbd> antaa kappaleelle toisen nimen amp#:ssa. Tiedosto ei muutu, ja tyhjä nimi palauttaa alkuperäisen.
- <kbd>Delete</kbd> poistaa valitut kappaleet albumista. Tiedostot säilyvät levyllä.

Ikkunan alareunassa näkyvät jonossa olevien, näkyvien ja kaikkien kappaleiden määrät sekä äänilaite.
