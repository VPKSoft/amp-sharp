# Omat tietosi

amp# ei muuta musiikkitiedostojasi, paitsi kun tallennat tunnisteita [kappaleen tietojen](track-information.md) välilehdellä **Tiedosto**.

## Varmuuskopio

**Tiedosto → Varmuuskopioi…** tallentaa albumit, arvosanat, jonot, valitut kuvat ja asetukset yhteen zip-tiedostoon. Musiikkitiedostot eivät ole siinä.

**Tiedosto → Palauta varmuuskopio…** korvaa nykyisen kirjaston ja asetukset varmuuskopiolla. Korvatusta kirjastosta jää alla olevaan kansioon kopio `library.before-restore.sqlite`, kunnes palautat tai tuot tietoja uudelleen.

## Tuonti edellisestä versiosta

**Tiedosto → Tuo edellisestä versiosta…** löytää edellisen amp#:n tiedot, jos sitä on käytetty samalla tietokoneella. Voit myös valita varmuuskopion tai kansion. Vanhoja tietoja ei muuteta, joten voit yhä käyttää edellistä versiota.

Tuonti korvaa kaiken nykyisessä kirjastossa. Se kertoo, mitkä musiikkitiedostot puuttuvat. Jos sinulla on WMA-tiedostoja, [muunna ne](convert-wma.md) ennen tuontia.

## Missä tiedot ovat

| Järjestelmä | Kansio |
|---|---|
| Windows | `%APPDATA%\net.vpksoft.amp` |
| Linux | `~/.local/share/net.vpksoft.amp` ja `~/.config/net.vpksoft.amp` |
| macOS | `~/Library/Application Support/net.vpksoft.amp` |

Sulje amp#, ennen kuin kopioit tai muutat näitä tiedostoja itse.

## Päivittäminen

**Ohje → Tietoja** kertoo, onko uutta versiota saatavilla. **Päivitä** lataa sen, ja **Asenna ja käynnistä uudelleen** ottaa sen käyttöön. Kirjastosi ja asetuksesi säilyvät.

## Internet

amp# käyttää internetiä vain, kun avaat **Ohje → Tietoja**, jolloin se etsii uutta versiota. Tämä ohje ja kaikki muu toimii ilman sitä.

## Komentorivi

| Valitsin | Toiminto |
|---|---|
| `-b`, `--backup <tiedosto>` | Varmuuskopioi zip-tiedostoon ja käynnistää amp#:n |
| `-r`, `--restore <tiedosto>` | Palauttaa varmuuskopion ja käynnistää amp#:n |
| `-h`, `--help` | Näyttää valitsimet |
| `-V`, `--version` | Näyttää version |

Vain yksi amp# voi olla auki kerrallaan, koska kaksi muuttaisi samoja tietoja. Uusi käynnistys tuo avoinna olevan ikkunan esiin. `--backup` toimii silloinkin, mutta `--restore` ei: sulje amp# ensin tai käytä valikkoa.
