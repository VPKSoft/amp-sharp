# Asetukset

**Työkalut → Asetukset** sisältää neljä välilehteä. Muutokset tulevat voimaan, kun painat **Ok**.

## Yleiset

Kieli, tumma tila ja se, mitä pääikkunassa näkyy: visualisointi, kansikuva ja arvosanasarake. **Tallenna ikkunan sijainti** avaa ikkunan siihen, mihin jätit sen.

## Toisto

![Toiston asetukset](images/preferences-playback.png)

### Satunnaistoisto

Jokainen kappale kuuluu yhteen neljästä ryhmästä:

| Ryhmä | Kappaleet |
|---|---|
| Hyvän arvosanan kappaleet | Arvosanasi on vähintään 3 tähteä |
| Huonon arvosanan ja ohitetut kappaleet | Arvosanasi on enintään 2 tähteä, tai ohitat kappaleen vähintään yhtä usein kuin kuuntelet sen |
| Loppuun soitetut kappaleet | Kuuntelet yleensä koko kappaleen |
| Uudet kappaleet | Ei vielä soitettu eikä ohitettu |

Liukusäätimet määräävät, kuinka usein satunnaistoisto valitsee kustakin ryhmästä. Ne ovat yhteensä aina 100 %, joten yhden siirtäminen muuttaa muita. Ryhmän koolla ei ole väliä: kun osuus on 45 %, lähes joka toisella kappaleella on hyvä arvosana, vaikka olisit arvioinut vain muutaman.

**Älä toista viimeisiä tiedostoja** estää samoja kappaleita tulemasta liian pian uudelleen. Jos ryhmä on niin pieni, ettei se voi tämän takia saada osuuttaan, amp# kertoo, paljonko se voi saada.

Jos poistat valinnan **Suosi kappaleita satunnaistoistossa**, kaikki kappaleet ovat yhtä todennäköisiä.

### Muut asetukset

- **Ohitettu, jos soitettu alle** määrää, milloin kappaleen vaihtaminen lasketaan ohittamiseksi.
- **Sekoitus pinojonossa** on se osa [pinojonon](queues.md) lopusta, joka saa uuden järjestyksen jokaisen kappaleen jälkeen.
- **Pysäytä, kun toistamattomia tiedostoja on** kertoo, montako peräkkäistä tiedostoa, joita ei voi toistaa, pysäyttää toiston.
- **Kun jono loppuu** voi jatkaa albumilla, pysäyttää toiston, palauttaa sivuun siirretyn jonon tai sulkea amp#:n.

## Hiljaiset tunnit

Keskeyttää toiston tai pienentää äänenvoimakkuutta joka päivä samaan aikaan. Aika voi jatkua keskiyön yli, esimerkiksi 23.00–8.00.

## Kappaleiden nimet

![Kappaleiden nimien asetukset](images/preferences-names.png)

Malli muodostaa kappalelistan nimet tunnisteista. Esimerkit näyttävät tuloksen heti.

| Teksti | Merkitys |
|---|---|
| `{artist}`, `{album}`, `{title}`, `{year}` | Esittäjä, albumi, kappale ja vuosi tunnisteista |
| `{track}` | Raidan numero. `{track:00}` on aina vähintään kaksinumeroinen |
| `{file}` | Tiedoston nimi |
| `{folder}` | Kansion nimi |

Kun tunniste puuttuu, sulkeet ja erotin sen ympäriltä jätetään pois. Jos nimestä tulee liian lyhyt tai siinä ei ole kirjaimia, käytetään tiedoston nimeä.

Malli ei vaikuta kappaleisiin, jotka olet nimennyt itse näppäimellä <kbd>F2</kbd>.
