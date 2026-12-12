# Bonnen-printer — Star SP300 WYSIWYG Studio

Een uitbreidbare, Nederlandstalige desktopapplicatie in **Rust** (`egui` / `eframe`) voor het ontwerpen, authentiek simuleren en afdrukken van bonnen, teksten, afbeeldingen, wiskundeformules, Wikipedia-artikelen en Nikoli-puzzels op de **Star Micronics SP300-serie** dot-matrixprinter.

---

## Functies

- **Authentieke Dot-Matrix WYSIWYG-simulator**:
  - Voert de echte gecompileerde Star SP300-commandostream (`ESC`/control codes) uit op een virtuele papierstrook met 7×9 (half-dot) en 5×9 bitmap-tekens, automatische hardware-regelhandhaving en getegelde GPU-weergave voor zeer lange documenten.
  - Live schatting van de uiteindelijke **papierlengte** (in `cm` onder 1 meter, automatisch in `m` vanaf 1 meter).
  - Asynchrone achtergrond-worker zodat de interface altijd vloeiend blijft reageren tijdens het typen.
- **Uitbreidbare blokken-editor**:
  - **Tekst**: lettertypes (`7×9` half-dot, `5×9` 2/3 pulsen), uitlijning, *Vet*, *2× Breed*, *2× Hoog*, *Onderstreept*, *Bovenstreept*, *Gemarkeerd (`ESC 4`)*, *Ondersteboven (`<SI>`)*, symboolkiezer en eigen tekens (`ESC %`).
  - **Artikel / Regel (L+R)**: links- en rechts-uitgelijnde bonregels met opvulteken en ondersteuning voor eigen tekens.
  - **Afbeeldingen**: PNG/JPEG/BMP/GIF/WebP met enkele dichtheid (`ESC K`, max 200 dots) en dubbele dichtheid (`ESC L`, max 400 half-dots met automatische non-adjacent-dot beveiliging), 4 dithering-algoritmes (*Drempelwaarde*, *Floyd-Steinberg*, *Atkinson*, *Bayer 4×4*), helderheid, contrast, drempel, inverteren en unidirectionele modus (`ESC U 1`).
  - **Wiskundeformules**: **Typst** (standaard, aanpasbaar in instellingen) en **LaTeX** met ingebouwde voorbeelden en caching.
  - **Markdown / TXT**: importeer `.md`- of `.txt`-bestanden of bewerk direct met ondersteuning voor koppen, vet, cursief, code, lijsten, citaten en scheidingslijnen.
  - **Wikipedia-artikelen**: haal artikelen op via titel, volledige URL of knop *Willekeurig* (NL/EN/DE/FR), als samenvatting of met instelbaar aantal alinea's (inclusief `∞`).
  - **Nikoli-puzzels** — via één `+ Puzzels ▾`-blok met visuele, doorzoekbare puzzelkiezer (preview-tegel per puzzel) én een apart **Puzzels**-werkbalk-tabblad waarmee je met één knop een puzzel genereert en afdrukt (of direct als PNG exporteert):
    - **Sudoku (9×9)** (gegarandeerd unieke oplossing, 4 moeilijkheidsgraden)
    - **Suguru / Tectonic** — langwerpig: vaste breedte 8 en handmatig in te voeren hoogte (8–512), gegenereerd met een efficiënte generator voor grote roosters
    - **Nonogram (Picross)** (`5×5`, `8×8`, `10×10`)
    - **Hitori**, **Nurikabe**, **Shikaku** (`7×7`–`10×10`)
    - **Woordzoeker** (`10×10`–`14×14`, uit de 2000 meest gebruikte Nederlandse woorden of een eigen woordlijst)
    - **Bingo** (5×5 B-I-N-G-O-kaart als tekst)
    - Alle puzzels ondersteunen: *Verbergen in voorbeeld (niet spieken)*, *Oplossing onderaan meedrukken*, *Regels meedrukken met de puzzel*, *Vaste seed* en automatisch vernieuwen na elke afdruk.
  - **Layout & Acties**: scheidingslijnen, witruimte, regelafstand, marges, zoemer (`<RS>`), optionele auto-cutter (`ESC d`) en kassalade (`<BEL>` / `<SUB>`).
- **Eigen Downloadbare Tekens (`ESC & 0`)**:
  - Interactieve 7×9 (half-dot, met automatische beveiliging tegen aangrenzende horizontale dots) en 5×9 pixel-editor voor maximaal 10 eigen tekens in printer-RAM.
- **Printerbediening, Virtuele Testmodus & Inspector**:
  - **Virtuele SP300 (Testmodus)** met simuleerbare `<ENQ>`-statusfouten (*Papier op*, *Mechanische fout*, enz.) om alles zonder fysieke printer te testen.
  - **RS-232C Serieel** (150–19200 bps, 7/8 databits, pariteit, 1/2 stopbits, flow control: Geen / DTR-Hardware / X-ON-X-OFF / STX-ETX blokmodus).
  - Live commando-disassembler, hex-dump, ruwe `.prn`-export en **PNG-export** (de gesimuleerde bon als afbeelding, via de `PNG`-knop naast *Afdrukken* of in het *Bestand*-menu).
- **Toegankelijkheid & Sjablonen**:
  - Donkere/lichte modus, hoog contrast, schaalbare tekstgrootte, inklapbaar zijpaneel en meldingen, `.bon.json` opslaan/openen en ingebouwde sjablonen (*Kassabon*, *SP300 Stijltest*, *Melding / Banner*, *Sudoku-puzzel*).

---

## Screenshots

**WYSIWYG-studio met live dot-matrix voorbeeld:**

![GUI met WYSIWYG-voorbeeld](docs/screenshots/gui-stijltest-preview.png)

**Gesimuleerde afdruk van de SP300 Stijltest (tekststijlen, afbeeldingen, Markdown, Sudoku, Suguru, Nonogram):**

![Gesimuleerde bon](docs/screenshots/stijltest-bon.png)

**Puzzels-tabblad: doorzoekbare puzzelkiezer met previews (incl. langwerpige Suguru) en één-knops afdrukken/PNG-export:**

![Puzzels-tabblad](docs/screenshots/puzzels-tab.png)

---

## Installatie

### 1. Benodigdheden installeren

Zorg dat **Rust** (`cargo`) en `git` zijn geïnstalleerd (bijv. via [rustup.rs](https://rustup.rs/) of je pakketbeheerder).

**Arch Linux:**
```bash
sudo pacman -S rust git curl zenity typst
```

**Debian / Ubuntu:**
```bash
sudo apt update
sudo apt install git curl zenity build-essential pkg-config libwayland-dev libxkbcommon-dev
# Rust installeren via rustup (indien nog niet aanwezig):
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# Optioneel voor wiskundeformules (Typst):
cargo install typst-cli
```

*(Optioneel: `typst` is alleen nodig voor wiskundeformules, `curl` voor Wikipedia-artikelen en `zenity`/`kdialog` voor bestandsdialogen.)*

### 2. Repository ophalen en bouwen

```bash
git clone https://github.com/Taektiek/bonnen-printer.git
cd bonnen-printer
```

**Direct starten (release-modus aanbevolen):**
```bash
cargo run --release
```

**Of systeembreed installeren in `~/.cargo/bin`:**
```bash
cargo install --path .
bonnen-printer
```

### 3. Seriële poort rechten (Linux)

Om de Star SP300 via een USB-naar-serieel adapter (`/dev/ttyUSB0`) aan te sturen, voeg je gebruiker toe aan de juiste groep en log eenmalig opnieuw in:

- **Arch Linux**: `sudo usermod -aG uucp $USER`
- **Debian / Ubuntu**: `sudo usermod -aG dialout $USER`

Zonder aangesloten printer werkt alles direct in de ingebouwde **Virtuele SP300 (Testmodus)**.

### Tests draaien

```bash
cargo test
```

---

## Sneltoetsen

| Sneltoets | Actie |
|---|---|
| `Ctrl+P` | Document afdrukken |
| `Ctrl+S` | Document opslaan (`.bon.json`) |
| `Ctrl+O` | Document openen |
| `Ctrl+N` | Nieuw leeg document |
| `Alt+↑` / `Alt+↓` | Geselecteerd blok omhoog/omlaag verplaatsen |

---

## Projectstructuur

```text
src/
├── protocol/     # Star SP300 stuurcodes, tekentabellen, graphics (ESC K/L), ESC &, math, Wikipedia, decoder
├── document/     # Documentmodel (.bon.json), PrinterProfile, SP300-regelvalidator, Markdown, compiler, sjablonen
├── puzzles/      # Puzzelregistry + generatoren (Sudoku, Suguru/tectonic, Nonogram, Hitori, Nurikabe, Shikaku, woordzoeker, Bingo)
├── simulator/    # Authentieke Star SP300 dot-matrix bitmap-simulator
├── transport/    # PrinterTransport trait (RS-232C serieel + virtuele testprinter)
└── ui/           # Nederlandstalige egui-interface: editor, puzzelkiezer, Puzzels-tab, PNG-export, worker, thema, inspector
```
