<p align="center"><img src="docs/images/logo.png" alt="Diktino" width="420"></p>

<p align="center">
<a href="README.md">English</a> · <a href="README.fr.md">Français</a> · <b>Deutsch</b>
</p>

# Diktino

Diktino ist eine kostenlose App zum **Diktieren** und zur **Transkription von Besprechungen**.
Die Spracherkennung läuft **auf Ihrem Computer** (Whisper / Parakeet): Ihre Stimme verlässt das Gerät nie.
Für die optionalen KI-Funktionen (Diktat verbessern, Zusammenfassung, Protokoll, Fragen zum Transkript) wählen Sie
**Ihren eigenen KI-Anbieter mit eigenem Schlüssel**, eine lokale KI oder gar keine KI.

- **Überall diktieren**: `Strg+Umschalt+Leertaste` halten, sprechen, loslassen. Der Text erscheint dort, wo der Cursor steht – in jedem Programm.
- **Besprechungen transkribieren**: Mikrofon + Systemton aufnehmen oder eine Audio-/Videodatei importieren. Sprecher werden getrennt.
- **KI nach Wahl**: Google Gemini (kostenloser Tarif), OpenAI, DeepSeek, Mistral, Groq, OpenRouter,
  Ollama oder LM Studio (100 % lokal) oder jede OpenAI-kompatible Schnittstelle.
- **Oberfläche auf Deutsch, Englisch und Französisch** (Einstellungen → Allgemein).
- **Dunkelmodus**: Mond/Sonne-Knopf unten links oder Einstellungen → Allgemein → Erscheinungsbild (Hell, Dunkel, Wie das System).
- **Sprecher benennen**: unter dem Transkript z. B. „Sprecher 1 heißt Ahmed“ oder „Sprecher 2 Frau Müller“ eingeben. Anderer Text wird eine Anmerkung (einklappbare Liste), die die KI berücksichtigt.
- **Privat**: kein Konto, keine Telemetrie. API-Schlüssel liegen im Schlüsselbund des Systems.
- Windows, Ubuntu/Linux und macOS (Apple Silicon).

| Diktieren | KI-Einstellungen |
| --- | --- |
| ![Diktieren](docs/images/dictation-de.png) | ![KI-Einstellungen](docs/images/ai-settings-de.png) |

![Startseite](docs/images/home-de.png)

![Besprechung im Dunkelmodus](docs/images/meeting-dark-de.png)

## Download

Die neueste Version finden Sie unter [Releases](../../releases).

| System | Datei |
| --- | --- |
| Windows 10/11 (64 Bit) | `Diktino-<version>-windows-x64-setup.exe` |
| Ubuntu / Debian (64 Bit) | `Diktino-<version>-ubuntu-amd64.deb` |
| Andere Linux-Systeme (64 Bit) | `Diktino-<version>-linux-x86_64.AppImage` |
| macOS (Apple Silicon M1–M4) | `Diktino-<version>-macos-arm64.dmg` |

## Installation

### Windows
1. `Diktino-…-windows-x64-setup.exe` ausführen.
2. Das Installationsprogramm ist nicht signiert. Erscheint Windows SmartScreen: **Weitere Informationen → Trotzdem ausführen**.
3. Diktino starten. Beim ersten Start wird das Spracherkennungsmodell geladen (ca. 500 MB, einmalig).

### Ubuntu / Debian
```bash
sudo apt install ./Diktino-0.2.0-ubuntu-amd64.deb
```
Danach **Diktino** im Anwendungsmenü starten.

AppImage (alle Distributionen):
```bash
sudo apt install libfuse2        # Ubuntu 22.04+, für AppImages nötig
chmod +x Diktino-0.2.0-linux-x86_64.AppImage
./Diktino-0.2.0-linux-x86_64.AppImage
```
Hinweise für Linux:
- Das globale Diktier-Tastenkürzel und das automatische Einfügen funktionieren am besten in einer **X11-Sitzung**
  („Ubuntu auf Xorg“ im Anmeldebildschirm).
  Kann der Text nicht eingefügt werden (z. B. unter Wayland), liegt er in der Zwischenablage: mit `Strg+V` einfügen.

### macOS (Apple Silicon)
1. Die `.dmg` öffnen und **Diktino** in **Programme** ziehen.
2. Die App ist nicht von Apple signiert. Beim ersten Mal: **Rechtsklick auf Diktino → Öffnen → Öffnen**.
   Meldet macOS, die App sei „beschädigt“, einmal im Terminal ausführen:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Diktino.app
   ```
3. In *Systemeinstellungen → Datenschutz & Sicherheit* **Mikrofon**, **Bedienungshilfen** (zum Einfügen des Diktats) und
   **Bildschirm- und Systemaudioaufnahme** (nur für Besprechungen mit Systemton) erlauben.

## KI einrichten (optional)

**Einstellungen → KI** öffnen, Anbieter wählen, Schlüssel einfügen, **Verbindung testen**, dann **Speichern**.

| Anbieter | Kosten | Schlüssel | Hinweise |
| --- | --- | --- | --- |
| Google Gemini | kostenloser Tarif (Tageslimit) | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) | Im kostenlosen Tarif darf Google die Texte zur Verbesserung seiner Dienste nutzen. |
| Ollama | kostenlos, lokal | [ollama.com/download](https://ollama.com/download) | `ollama pull llama3.2` – nichts verlässt den Computer. |
| LM Studio | kostenlos, lokal | [lmstudio.ai](https://lmstudio.ai) | Modell laden und lokalen Server starten. |
| OpenAI | kostenpflichtig | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | |
| DeepSeek | kostenpflichtig, sehr günstig | [platform.deepseek.com/api_keys](https://platform.deepseek.com/api_keys) | Server in China. |
| Mistral AI | Testtarif / kostenpflichtig | [console.mistral.ai/api-keys](https://console.mistral.ai/api-keys) | Europäischer Anbieter. |
| Groq | kostenloser Tarif | [console.groq.com/keys](https://console.groq.com/keys) | Sehr schnell. |
| OpenRouter | kostenlose und kostenpflichtige Modelle | [openrouter.ai/keys](https://openrouter.ai/keys) | Ein Schlüssel für viele Modelle. |
| Andere | – | – | Jede OpenAI-kompatible Schnittstelle (`…/v1/chat/completions`): vLLM, LocalAI, Azure, Together … |

Gesendet wird nur **Text** (das Diktat oder Transkript, das die KI bearbeiten soll). Audio wird nie gesendet.

## Bedienung

- **Diktieren**: Cursor in ein Textfeld setzen, `Strg+Umschalt+Leertaste` halten, sprechen, loslassen.
  Auf der Seite **Diktieren** lassen sich das Tastenkürzel und der Modus „einmal drücken zum Starten, nochmal zum Beenden“ einstellen.
  „Mit KI verbessern“ glättet den Text vor dem Einfügen (KI-Anbieter nötig).
- **Besprechungen**: **Aufnahme starten** klicken oder eine Audio-/Videodatei ins Fenster ziehen. Danach
  Zusammenfassung oder Protokoll erstellen oder Fragen zum Transkript stellen.
- **Sprache der Oberfläche**: *Einstellungen → Allgemein → Sprache der Oberfläche* (English, Français, Deutsch).
- **Diktiersprache**: automatisch erkennen oder feste Sprache (schneller und genauer).

## Selbst bauen

Siehe Abschnitt „Build from source“ im [englischen README](README.md#build-from-source).

## Lizenz und Danksagung

MIT-Lizenz, siehe [LICENSE.md](LICENSE.md).
Diktino basiert auf [Meetily](https://github.com/Zackriya-Solutions/meeting-minutes) von Zackriya Solutions (MIT)
und nutzt Code aus [Handy](https://github.com/cjpais/Handy) von CJ Pais (MIT); siehe [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
