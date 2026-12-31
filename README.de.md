<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

Ein nativer Reader für PDFs und E-Books unter Linux. Er öffnet **PDF, EPUB, MOBI / AZW3, FB2, Word (DOCX), ODT, HTML, Markdown, TXT und Comics als CBZ / CBT**. Ein Konto ist nicht nötig. Die Oberfläche nutzt **Native Shell (NSH) und TSX**, ohne Qt, Electron oder WebView.

![Die Startseite: angefangene Bücher mit Lesestand, Leseziel und zuletzt hinzugefügte Bücher](docs/img/de/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/de/read-sepia.webp" alt="Zwei Buchseiten auf sepiafarbenem Papier"><br>Das Papier des Buches reicht bis an den Fensterrand</td>
    <td width="50%"><img src="docs/img/de/read-dark.webp" alt="Zwei Buchseiten bei Nacht"><br>Dieselben Seiten bei Nacht</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/de/player.webp" alt="Der Player zum Vorlesen mit Umschlag und Text in Sätzen"><br>Vorlesen, Satz für Satz</td>
    <td width="50%"><img src="docs/img/de/columns.webp" alt="Ein zweispaltiges PDF mit Gliederung in der Seitenleiste"><br>Ein zweispaltiges PDF mit seiner Gliederung</td>
  </tr>
</table>

## Funktionen

- **E-Books, in Seiten gesetzt**: Schrift, Größe, Stärke, Abstände und Ränder, für alle Bücher oder nur eines. Suchen, Auswählen und Markieren wie im PDF.
- **Startseite und Bibliothek**: angefangene Bücher, Leseziel, Umschläge, Suche, Favoriten, Listen und OPDS-Kataloge.
- **Vorlesen**: Text in Sätzen, Kapitel, Tempo und Timer. Mit der Stimme des Systems, einer freien Stimme auf deinem Rechner oder eigenem Schlüssel für MiniMax, ElevenLabs, Azure, CosyVoice und andere.
- **Für Fachartikel**: Lesen nach Spalten, Vorschau von Zitaten und Abbildungen, zwei Stellen nebeneinander, Sprung in den LaTeX-Quelltext mit SyncTeX.
- **Notizen**: Markieren, Unterstreichen, Handschrift und Haftnotizen, exportierbar als Markdown, HTML, CSV oder Text. Die Originaldatei bleibt unverändert.
- **Umblättern ohne Berührung**: zweimal vor der Kamera kneifen. Die Erkennung läuft auf deinem Rechner.
- **Wissensgraph des Buchs** (`k`): Ein Sprachmodell deiner Wahl, auch lokal mit Ollama, liest Kapitel für Kapitel und listet Personen, Orte, Ereignisse, Dinge und ihre Beziehungen auf. Jeder Eintrag ist mit einem Zitat belegt und führt zur Stelle im Text.
- **Außerdem**: Tabs, Befehlspalette (Ctrl+K), Offline-Wörterbücher, Formulare, Drucken, Statistik, Sicherung und Synchronisierung, vierzehn Farbschemata und neunzehn Sprachen.

## Voraussetzungen

Die Anwendung ist derzeit für **Linux** gedacht. PDFium und ONNX Runtime für x86-64 liegen im Repository.

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust und Cargo, ein C++20-Compiler und CMake 3.25 oder neuer
- GTK4 und SDL3
- Eine Kamera, nur für Gesten

## Bauen und installieren

Ein fertiges Paket gibt es noch nicht. Im Hauptverzeichnis des Repositorys:

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
nsh package nsh-app --target linux --icon share/ultrareader.svg
bin/install
```

Installiert wird unter `~/.local`. Danach `ultrareader path/to/book.epub` ausführen oder **UltraReader** über das Anwendungsmenü öffnen.

## Datenschutz

Bücher, PDFs und Kamerabilder werden auf deinem Rechner verarbeitet und nicht hochgeladen. Nur wenn du eine Cloudstimme oder ein Cloudmodell wählst, gehen die vorgelesenen Sätze oder die gelesenen Kapitel an diesen Dienst. Bücher mit DRM lassen sich nicht öffnen.

## Lizenz

[MIT-Lizenz](LICENSE). Komponenten und Modelle Dritter behalten ihre eigenen Lizenzen; siehe [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Tests, alle Tastenkürzel, Gesten und der Aufbau des Projekts stehen in der [englischen README](README.md). Dieser Text ist maschinell übersetzt; Korrekturen sind willkommen.
