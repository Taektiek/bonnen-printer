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
  - **Nikoli-puzzels (`+ Puzzels ▾`)**:
    - **Sudoku (9×9)** (gegarandeerd unieke oplossing, 4 moeilijkheidsgraden)
    - **Suguru / Tectonic** (`5×5`, `6×6`, `7×7`, gegarandeerd unieke oplossing)
    - **Nonogram (Picross)** (`5×5`, `8×8`, `10×10`)
    - Alle puzzels ondersteunen: standaard alleen het raster zonder extra tekst, *Verbergen in voorbeeld (niet spieken)*, *Oplossing onderaan meedrukken*, *Vaste seed* en automatisch vernieuwen na elke afdruk.
  - **Layout & Acties**: scheidingslijnen, witruimte, regelafstand, marges, zoemer (`<RS>`), optionele auto-cutter (`ESC d`) en kassalade (`<BEL>` / `<SUB>`).
- **Eigen Downloadbare Tekens (`ESC & 0`)**:
  - Interactieve 7×9 (half-dot, met automatische beveiliging tegen aangrenzende horizontale dots) en 5×9 pixel-editor voor maximaal 10 eigen tekens in printer-RAM.
- **Printerbediening, Virtuele Testmodus & Inspector**:
  - **Virtuele SP300 (Testmodus)** met simuleerbare `<ENQ>`-statusfouten (*Papier op*, *Mechanische fout*, enz.) om alles zonder fysieke printer te testen.
  - **RS-232C Serieel** (150–19200 bps, 7/8 databits, pariteit, 1/2 stopbits, flow control: Geen / DTR-Hardware / X-ON-X-OFF / STX-ETX blokmodus).
  - Live commando-disassembler, hex-dump en ruwe `.prn`-export.
- **Toegankelijkheid & Sjablonen**:
  - Donkere/lichte modus, hoog contrast, schaalbare tekstgrootte, inklapbaar zijpaneel en meldingen, `.bon.json` opslaan/openen en ingebouwde sjablonen (*Kassabon*, *SP300 Stijltest*, *Melding / Banner*, *Sudoku-puzzel*).

---

## Vereisten

- **Rust** (edition 2024, `cargo`)
- **Linux** (Wayland of X11)
- Optioneel (voor extra bloktypes):
  - `typst` (voor Typst- en LaTeX-wiskundeformules) en eventueel `latex` + `dvipng` (TeX Live)
  - `curl` (voor het ophalen van Wikipedia-artikelen)
  - `zenity` of `kdialog` (voor bestandsdialogen)

---

## Bouwen & Starten

```bash
# Ontwikkelversie starten
cargo run

# Geoptimaliseerde release-versie starten (aanbevolen voor zware afbeeldingen/artikelen)
cargo run --release

# Unit- en integratietests draaien
cargo test
```

> **Tip voor seriële poort op Linux**: zorg dat je gebruiker in de groep `uucp` (Arch) of `dialout` (Debian/Ubuntu) zit om `/dev/ttyUSB0` te mogen openen.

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
├── puzzles/      # Nikoli-puzzelgeneratoren (Sudoku, Suguru, Nonogram)
├── simulator/    # Authentieke Star SP300 dot-matrix bitmap-simulator
├── transport/    # PrinterTransport trait (RS-232C serieel + virtuele testprinter)
└── ui/           # Nederlandstalige egui-interface, achtergrond-worker, thema, pixel-editor, inspector
```
