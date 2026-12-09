<p align="center"><img src="docs/images/logo.png" alt="Diktino" width="420"></p>

<p align="center">
<b>English</b> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a>
</p>

# Diktino

Diktino is a free desktop app for **dictation** and **meeting transcription**.
Speech recognition runs **on your computer** (Whisper / Parakeet): your voice never leaves your device.
For the optional AI features (polish a dictation, summary, minutes, "ask the transcript") you choose
**your own AI provider with your own key**, or a local AI, or no AI at all.

- **Dictate anywhere**: hold `Ctrl+Shift+Space`, speak, release. The text is typed where your cursor is, in any program.
- **Transcribe meetings**: record microphone + system audio, or import an audio/video file. Speakers are separated.
- **AI of your choice**: Google Gemini (free tier), OpenAI, DeepSeek, Mistral, Groq, OpenRouter,
  Ollama or LM Studio (100 % local), or any OpenAI-compatible API.
- **Interface in English, French and German** (Settings → General).
- **Dark mode**: moon/sun button at the bottom left, or Settings → General → Appearance (Light, Dark, Same as system).
- **Name the speakers**: below the transcript, type e.g. “Speaker 1 is called Ahmed” or “Speaker 2 Mrs Miller”. Any other text becomes a note (folding list) that the AI takes into account.
- **Private**: no account, no telemetry. API keys are stored in your system keychain.
- Windows, Ubuntu/Linux and macOS (Apple Silicon).

| Dictation | AI settings |
| --- | --- |
| ![Dictation](docs/images/dictation-en.png) | ![AI settings](docs/images/ai-settings-en.png) |

![Home](docs/images/home-en.png)

![Meeting in dark mode](docs/images/meeting-dark-en.png)

## Download

Get the latest version on the [Releases page](../../releases).

| System | File |
| --- | --- |
| Windows 10/11 (64-bit) | `Diktino-<version>-windows-x64-setup.exe` |
| Ubuntu / Debian (64-bit) | `Diktino-<version>-ubuntu-amd64.deb` |
| Other Linux (64-bit) | `Diktino-<version>-linux-x86_64.AppImage` |
| macOS (Apple Silicon M1–M4) | `Diktino-<version>-macos-arm64.dmg` |

## Installation

### Windows
1. Run `Diktino-…-windows-x64-setup.exe`.
2. The installer is not code-signed. If Windows SmartScreen appears, click **More info → Run anyway**.
3. Start Diktino. On first start it downloads the speech recognition model (about 500 MB, once).

### Ubuntu / Debian
```bash
sudo apt install ./Diktino-0.2.0-ubuntu-amd64.deb
```
Then start **Diktino** from the applications menu.

AppImage (any distribution):
```bash
sudo apt install libfuse2        # Ubuntu 22.04+, needed by AppImages
chmod +x Diktino-0.2.0-linux-x86_64.AppImage
./Diktino-0.2.0-linux-x86_64.AppImage
```
Notes for Linux:
- The global dictation hotkey and automatic typing work best in an **X11 session** ("Ubuntu on Xorg" on the login screen).
  If the text cannot be typed (for example under Wayland), it stays in the clipboard: paste it with `Ctrl+V`.

### macOS (Apple Silicon)
1. Open the `.dmg` and drag **Diktino** to **Applications**.
2. The app is not signed by Apple. The first time, **right-click Diktino → Open → Open**.
   If macOS says the app "is damaged", run once in Terminal:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Diktino.app
   ```
3. Allow **Microphone**, **Accessibility** (to type the dictated text) and **Screen & System Audio Recording**
   (only for meeting recordings with system sound) in *System Settings → Privacy & Security*.

## Setting up the AI (optional)

Open **Settings → AI**, choose a provider, paste your key, click **Test connection**, then **Save**.

| Provider | Cost | Where to get a key | Notes |
| --- | --- | --- | --- |
| Google Gemini | free tier (daily limits) | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) | In the free tier Google may use your texts to improve its services. |
| Ollama | free, local | [ollama.com/download](https://ollama.com/download) | `ollama pull llama3.2` — nothing leaves your computer. |
| LM Studio | free, local | [lmstudio.ai](https://lmstudio.ai) | Load a model and start the local server. |
| OpenAI | paid | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | |
| DeepSeek | paid, very cheap | [platform.deepseek.com/api_keys](https://platform.deepseek.com/api_keys) | Servers in China. |
| Mistral AI | free trial / paid | [console.mistral.ai/api-keys](https://console.mistral.ai/api-keys) | European provider. |
| Groq | free tier | [console.groq.com/keys](https://console.groq.com/keys) | Very fast. |
| OpenRouter | free and paid models | [openrouter.ai/keys](https://openrouter.ai/keys) | One key for many models. |
| Other | — | — | Any OpenAI-compatible API (`…/v1/chat/completions`): vLLM, LocalAI, Azure, Together … |

What is sent: only **text** (the dictation or transcript you ask the AI to work on). Audio is never sent.

## Using Diktino

- **Dictation**: put the cursor in any text field, hold `Ctrl+Shift+Space`, speak, release.
  You can change the shortcut and switch to "press once to start, press again to stop" on the **Dictate** page.
  "Improve with AI" polishes the text before it is inserted (needs an AI provider).
- **Meetings**: click **Start recording**, or drag an audio/video file onto the window. After the recording,
  create a summary or minutes, or ask questions about the transcript.
- **Language of the interface**: *Settings → General → Interface language* (English, Français, Deutsch).
- **Language of dictation**: automatic detection or a fixed language (faster and more accurate).

## Build from source

Requirements: Rust 1.99.1, Node.js 20, pnpm 9.15.9, CMake, Clang.
Linux additionally: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev libasound2-dev libpulse-dev libxdo-dev libsecret-1-dev patchelf`.

```bash
# sidecar used for local summaries (once)
CMAKE_DISABLE_FIND_PACKAGE_OpenSSL=TRUE cargo build --release -p llama-helper
mkdir -p frontend/src-tauri/binaries
cp target/release/llama-helper frontend/src-tauri/binaries/llama-helper-$(rustc -vV | sed -n 's/host: //p')

cd frontend
pnpm install --frozen-lockfile
pnpm run tauri:dev      # development
pnpm run tauri:build    # installers in target/release/bundle/
```
On Windows, build whisper.cpp with clang-cl (see `.github/workflows/build.yml`): with MSVC it is 10–20× slower.
More details: [docs/BUILDING.md](docs/BUILDING.md).

## Licence and credits

MIT licence, see [LICENSE.md](LICENSE.md).
Diktino is based on [Meetily](https://github.com/Zackriya-Solutions/meeting-minutes) by Zackriya Solutions (MIT)
and uses code from [Handy](https://github.com/cjpais/Handy) by CJ Pais (MIT); see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
Speech recognition: [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and NVIDIA Parakeet (ONNX).
