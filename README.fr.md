<p align="center"><img src="docs/images/logo.png" alt="Diktino" width="420"></p>

<p align="center">
<a href="README.md">English</a> · <b>Français</b> · <a href="README.de.md">Deutsch</a>
</p>

# Diktino

Diktino est une application gratuite pour la **dictée** et la **transcription de réunions**.
La reconnaissance vocale fonctionne **sur votre ordinateur** (Whisper / Parakeet) : votre voix ne quitte jamais l'appareil.
Pour les fonctions IA facultatives (améliorer une dictée, résumé, procès-verbal, questions sur la transcription), vous choisissez
**votre propre fournisseur d'IA avec votre propre clé**, ou une IA locale, ou pas d'IA du tout.

- **Dicter partout** : maintenez `Ctrl+Maj+Espace`, parlez, relâchez. Le texte s'écrit là où se trouve le curseur, dans n'importe quel programme.
- **Transcrire des réunions** : enregistrement micro + son de l'ordinateur, ou import d'un fichier audio/vidéo. Les intervenants sont séparés.
- **L'IA de votre choix** : Google Gemini (gratuit), OpenAI, DeepSeek, Mistral, Groq, OpenRouter,
  Ollama ou LM Studio (100 % local), ou toute API compatible OpenAI.
- **Interface en français, anglais et allemand** (Paramètres → Général).
- **Mode sombre** : bouton lune/soleil en bas à gauche, ou Paramètres → Général → Apparence (Clair, Sombre, Comme le système).
- **Nommer les intervenants** : sous la transcription, écrivez par ex. « Intervenant 1 s'appelle Ahmed » ou « Intervenant 2 Mme Martin ». Tout autre texte devient une note (liste repliable), prise en compte par l'IA.
- **Privé** : pas de compte, pas de télémétrie. Les clés API sont gardées dans le trousseau sécurisé du système.
- Windows, Ubuntu/Linux et macOS (Apple Silicon).

| Dictée | Paramètres IA |
| --- | --- |
| ![Dictée](docs/images/dictation-fr.png) | ![Paramètres IA](docs/images/ai-settings-fr.png) |

![Accueil](docs/images/home-fr.png)

![Réunion en mode sombre](docs/images/meeting-dark-fr.png)

## Téléchargement

Dernière version sur la [page Releases](../../releases).

| Système | Fichier |
| --- | --- |
| Windows 10/11 (64 bits) | `Diktino-<version>-windows-x64-setup.exe` |
| Ubuntu / Debian (64 bits) | `Diktino-<version>-ubuntu-amd64.deb` |
| Autres Linux (64 bits) | `Diktino-<version>-linux-x86_64.AppImage` |
| macOS (Apple Silicon M1–M4) | `Diktino-<version>-macos-arm64.dmg` |

## Installation

### Windows
1. Lancez `Diktino-…-windows-x64-setup.exe`.
2. L'installateur n'est pas signé. Si Windows SmartScreen s'affiche : **Informations complémentaires → Exécuter quand même**.
3. Démarrez Diktino. Au premier démarrage, il télécharge le modèle de reconnaissance vocale (environ 500 Mo, une seule fois).

### Ubuntu / Debian
```bash
sudo apt install ./Diktino-0.2.0-ubuntu-amd64.deb
```
Puis lancez **Diktino** depuis le menu des applications.

AppImage (toutes distributions) :
```bash
sudo apt install libfuse2        # Ubuntu 22.04+, nécessaire pour les AppImage
chmod +x Diktino-0.2.0-linux-x86_64.AppImage
./Diktino-0.2.0-linux-x86_64.AppImage
```
Remarques Linux :
- Le raccourci de dictée global et la saisie automatique fonctionnent le mieux dans une **session X11**
  (« Ubuntu sur Xorg » sur l'écran de connexion).
  Si le texte ne peut pas être tapé (par ex. sous Wayland), il reste dans le presse-papiers : collez-le avec `Ctrl+V`.

### macOS (Apple Silicon)
1. Ouvrez le `.dmg` et glissez **Diktino** dans **Applications**.
2. L'application n'est pas signée par Apple. La première fois : **clic droit sur Diktino → Ouvrir → Ouvrir**.
   Si macOS dit que l'application « est endommagée », exécutez une fois dans le Terminal :
   ```bash
   xattr -dr com.apple.quarantine /Applications/Diktino.app
   ```
3. Autorisez **Microphone**, **Accessibilité** (pour taper le texte dicté) et **Enregistrement de l'écran et de l'audio système**
   (seulement pour enregistrer le son des réunions) dans *Réglages Système → Confidentialité et sécurité*.

## Configurer l'IA (facultatif)

Ouvrez **Paramètres → IA**, choisissez un fournisseur, collez votre clé, cliquez sur **Tester la connexion**, puis **Enregistrer**.

| Fournisseur | Prix | Où obtenir une clé | Remarques |
| --- | --- | --- | --- |
| Google Gemini | gratuit (limites par jour) | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) | En gratuit, Google peut utiliser vos textes pour améliorer ses services. |
| Ollama | gratuit, local | [ollama.com/download](https://ollama.com/download) | `ollama pull llama3.2` — rien ne quitte votre ordinateur. |
| LM Studio | gratuit, local | [lmstudio.ai](https://lmstudio.ai) | Chargez un modèle et démarrez le serveur local. |
| OpenAI | payant | [platform.openai.com/api-keys](https://platform.openai.com/api-keys) | |
| DeepSeek | payant, très bon marché | [platform.deepseek.com/api_keys](https://platform.deepseek.com/api_keys) | Serveurs en Chine. |
| Mistral AI | essai gratuit / payant | [console.mistral.ai/api-keys](https://console.mistral.ai/api-keys) | Fournisseur européen. |
| Groq | gratuit (avec limites) | [console.groq.com/keys](https://console.groq.com/keys) | Très rapide. |
| OpenRouter | modèles gratuits et payants | [openrouter.ai/keys](https://openrouter.ai/keys) | Une clé pour beaucoup de modèles. |
| Autre | — | — | Toute API compatible OpenAI (`…/v1/chat/completions`) : vLLM, LocalAI, Azure, Together … |

Ce qui est envoyé : uniquement du **texte** (la dictée ou la transcription que vous demandez à l'IA de traiter). L'audio n'est jamais envoyé.

## Utilisation

- **Dictée** : placez le curseur dans un champ de texte, maintenez `Ctrl+Maj+Espace`, parlez, relâchez.
  Dans la page **Dicter**, vous pouvez changer le raccourci et choisir « appuyer une fois pour démarrer, encore une fois pour arrêter ».
  « Améliorer avec l'IA » corrige le texte avant de l'insérer (nécessite un fournisseur d'IA).
- **Réunions** : cliquez sur **Démarrer l'enregistrement**, ou glissez un fichier audio/vidéo dans la fenêtre. Ensuite,
  créez un résumé ou un procès-verbal, ou posez des questions sur la transcription.
- **Langue de l'interface** : *Paramètres → Général → Langue de l'interface* (English, Français, Deutsch).
- **Langue de la dictée** : détection automatique ou langue fixe (plus rapide et plus précis).

## Compiler soi-même

Voir la section « Build from source » du [README anglais](README.md#build-from-source).

## Licence et crédits

Licence MIT, voir [LICENSE.md](LICENSE.md).
Diktino est basé sur [Meetily](https://github.com/Zackriya-Solutions/meeting-minutes) de Zackriya Solutions (MIT)
et utilise du code de [Handy](https://github.com/cjpais/Handy) de CJ Pais (MIT) ; voir [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
