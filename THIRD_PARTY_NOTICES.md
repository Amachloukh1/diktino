# Third-Party Notices

Diktino includes code adapted from the following projects.

## Handy

- Source: https://github.com/cjpais/Handy
- License: MIT
- Used for: the system-wide dictation feature ("Diktieren"): global push-to-talk
  hotkey handling, microphone capture flow, silence trimming, clipboard paste with
  restore of the previous clipboard (simulated Ctrl+V via enigo), and the
  recording overlay window.
- Files: `frontend/src-tauri/src/dictation/`, `frontend/public/dictation-overlay.html`,
  `frontend/public/dictation-overlay.js`

```
MIT License

Copyright (c) 2025 CJ Pais

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## CAM++ speaker embedding model (3D-Speaker)

- Source: https://github.com/modelscope/3D-Speaker (model `iic/speech_campplus_sv_en_voxceleb_16k`),
  ONNX export from https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models
- License: Apache License 2.0
- Used for: speaker labels ("Sprecher 1", "Sprecher 2", …) in meeting transcripts.
  The model file `speaker/campplus.onnx` is downloaded at build time
  (`frontend/src-tauri/build/speaker_model.rs`, pinned by SHA-256) and shipped
  unmodified with the Windows builds. Code: `frontend/src-tauri/src/diktat/speakers.rs`.
