# Optional local language packs

The [portable packs](../../portable/assets/locales) contain Russian and Ukrainian translations. Copy all three JSON files into assets/locales beside the EXE. Keys use ID: followed by the uppercase SHA-256 hex digest of the normalized uppercase UTF-8 lookup key. Plain local keys are also supported and take priority. Unmatched dialogue falls back to the supplied image.

To use a compatible pack that you are authorized to use, put its UTF-8 JSON files in `assets/locales/` next to `BahamutLagoonRWE.exe`, then restart. The current working directory is also checked; files beside the executable take precedence. No Python installation or new build is required.

| Optional filename | Contents |
| --- | --- |
| ru_rwe.json, uk_rwe.json | Per-language objects mapping source keys to single translated strings |
| ru_draft.json, uk_draft.json | Lower-priority optional drafts in the same format |
| battle_rwe.json | Map from a source key to an array of two strings, Russian followed by Ukrainian |

For example, a small private two-language battle file may contain `{"DEMO":["Тест","Зразок"]}`. The port looks up the text only when the corresponding game field is rendered; this synthetic example does not add a game command. Unrecognized or missing files are ignored and don't modify the game image. Keep all private language packs out of any source archive, commit or public release.
