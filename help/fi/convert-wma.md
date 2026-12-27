# WMA-tiedostojen muuntaminen

amp# ei toista WMA-tiedostoja. Muunna ne ilmaisella ohjelmalla M4A-, MP3- tai FLAC-muotoon.

| Muoto | Milloin sitä kannattaa käyttää |
|---|---|
| **M4A** (suositus) | Pienet tiedostot, hyvä laatu |
| MP3 | Toimii parhaiten muissa laitteissa |
| FLAC | Laatu ei enää heikkene, mutta tiedostot ovat noin 4–5 kertaa WMA-tiedostoja suurempia |

Muuntaminen ei koskaan paranna laatua. M4A ja MP3 heikentävät sitä vielä hieman, mutta nopeudella 256 kb/s eroa ei yleensä kuule.

**Oletko siirtymässä amp#:n .NET-versiosta?** Muunna tiedostot *ennen* kuin tuot vanhat tietosi. Pidä muunnetut tiedostot samoissa kansioissa ja samannimisinä. Silloin niiden arvosanat ja soittokerrat säilyvät tuonnissa.

## FFmpeg

1. Asenna FFmpeg:
   - Windows: `winget install --id Gyan.FFmpeg --exact`, ja avaa sitten uusi PowerShell-ikkuna
   - macOS: `brew install ffmpeg`
   - Debian ja Ubuntu: `sudo apt install ffmpeg`
2. Muunna yksi tiedosto tällä komennolla:

```
ffmpeg -i "song.wma" -map 0:a:0 -map_metadata 0 -c:a aac -b:a 256k "song.m4a"
```

Jos haluat muuntaa Windowsissa kansion ja sen alikansiot, muuta kahta ensimmäistä riviä ja suorita tämä PowerShellissä:

```powershell
$folder = "C:\Music"
$format = "m4a"   # m4a, mp3 or flac

$codec = @{
    m4a  = "-c:a", "aac", "-b:a", "256k"
    mp3  = "-af", "aresample=async=1", "-c:a", "libmp3lame", "-b:a", "256k"
    flac = "-c:a", "flac", "-sample_fmt", "s16"
}[$format]

Get-ChildItem -LiteralPath $folder -Recurse -File -Filter *.wma | ForEach-Object {
    $target = [IO.Path]::ChangeExtension($_.FullName, $format)
    if (Test-Path -LiteralPath $target) { "Skipped, already exists: $target"; return }
    ffmpeg -nostdin -v error -i $_.FullName -map 0:a:0 -map_metadata 0 @codec $target
    if ($LASTEXITCODE -eq 0) { "Converted: $target" } else { "FAILED: $($_.FullName)" }
}
```

Uudet tiedostot tulevat alkuperäisten viereen. Olemassa olevia tiedostoja ei korvata eikä WMA-tiedostoja poisteta. Jos jonkin tiedoston muuntaminen epäonnistuu, poista keskeneräinen uusi tiedosto ennen uutta yritystä.

Yhteen kappaleeseen menee yleensä muutama sekunti. Jos FFmpeg näyttää jumiutuvan, paina Ctrl+C, poista keskeneräinen uusi tiedosto ja muunna kappale WAV-tiedoston kautta:

```
ffmpeg -i "song.wma" -map 0:a:0 -c:a pcm_s16le "temp.wav"
ffmpeg -i "temp.wav" -i "song.wma" -map 0:a:0 -map_metadata 1 -c:a aac -b:a 256k "song.m4a"
```

Poista sitten `temp.wav` ja suorita ylempi komentosarja uudelleen lopuille tiedostoille.

## Muut ohjelmat

[fre:ac](https://www.freac.org) on ilmainen muunnin, jossa on graafinen käyttöliittymä, ja WMA on sen tuettujen muotojen luettelossa. Kokeile ensin yhdellä kappaleella, ja tallenna muunnetut tiedostot samoihin kansioihin samoilla nimillä.

## Lopuksi

Kuuntele muutama uusi tiedosto ja tarkista niiden tunnisteet, ennen kuin poistat WMA-tiedostoja. Yllä olevat FFmpeg-komennot eivät kopioi kansikuvia. Kopiosuojattuja (DRM) WMA-tiedostoja ei voi muuntaa näin.
