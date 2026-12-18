# Bahamut Lagoon RUST Windows Edition

![Bahamut Lagoon: Rust Windows Edition](assets/branding/bahamut-lagoon-rwe.png)

**Bahamut Lagoon RWE** is Santolege's unofficial Windows port of Square's Super Famicom tactical RPG. It recompiles game code from your own cartridge image into a native Windows x64 application. The Rust runtime handles the console's graphics, sound and input. The port menu can be displayed in English, Russian or Ukrainian. With the public kit's default data, the story text comes from the supplied image.

[GitHub releases](https://github.com/Santolege/BahamutLagoonRWE/releases) · [Project page on itch.io](https://santolege.itch.io/bahamut-lagoon-rwe) · [Report an issue](https://github.com/Santolege/BahamutLagoonRWE/issues)

## What you download

The GitHub release is a **source kit**, not a ready-to-play game. It includes the recompiler, runtime, Windows application source and build script. The build creates `BahamutLagoonRWE.exe` on **your** computer. It does **not** include a cartridge ROM, console firmware, a translation patch or dialogue pack, a commercial soundtrack, or a prebuilt game executable.

## Build and play on Windows 10 or 11 (x64)

1. Download and extract the source kit from **Releases**, or clone this repository. Open PowerShell in the folder containing `build.ps1`.
2. Install [Rust for Windows x64](https://rust-lang.org/tools/install/) with Cargo. For the standard MSVC toolchain, install the [C++ build tools and Windows SDK](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup). Reopen PowerShell after installation. The first build needs internet access to fetch Cargo dependencies.
3. Supply **two separate files** that you are entitled to use. The cartridge ROM is not a substitute for the console firmware:

   | Input | Supported reference |
   | --- | --- |
   | Game | Japanese cartridge image with the DeJap English translation applied, **4,194,304 bytes** without a copier header. Other revisions and patches are unverified. |
   | Sound processor firmware | Standard SNES **SPC700 IPL**, **64 bytes**. Required even if you intend to play with sound muted. |

   Enter their paths and check their SHA-256 hashes:

   ```powershell
   $rom = Read-Host 'Full path to your ROM (without quotes)'
   $ipl = Read-Host 'Full path to your 64-byte SPC700 IPL file (without quotes)'
   Get-FileHash -LiteralPath $rom, $ipl -Algorithm SHA256
   ```

   Game (unheadered): `5112d4d9ee7c69f879c81c0d2050e4eccb95bb490dca40898e0b000854241da4`. A file with a 512-byte copier header has a different on-disk hash.

   SPC700 IPL: `c95f88b299030d5afa55b1031e2b5ef2dff650c4b4e6bb6f8b1359436521278f`.

4. In the same PowerShell window, generate the game code, compile the application and launch it:

   ```powershell
   .\build.ps1 -RomPath $rom -IplPath $ipl -SeedsPath .\seeds.json -Run
   ```

   Leave out `-Run` to build without starting the game. A plain `cargo build` is **not** a substitute for this step on a fresh checkout: the game-specific source is generated locally.

5. For later sessions, run the executable from the **same working folder** and pass the same ROM. You do not need to rebuild for every session.

   ```powershell
   # Set $rom again if you opened a new PowerShell window.
   $rom = Read-Host 'Full path to your ROM (without quotes)'
   .\target\release\BahamutLagoonRWE.exe --rom $rom --lang en
   ```

## Playing

- **Language:** `--lang en`, `--lang ru` and `--lang uk` select the port's own menu language. Choosing Russian or Ukrainian does **not** translate the entire game: the public kit contains no story or battle dialogue pack. Without separately supplied compatible localization data, game dialogue falls back to the ROM.
- **Keyboard defaults:** arrow keys move; `X` / `Z` map to SNES A / B, `V` / `C` to X / Y, and `Q` / `E` to L / R. `Enter` is Start; right `Shift` is Select. Press `F1` during play to open or close the port menu.
- **Save data:** by default, cartridge saves use `bahamut_lagoon.srm` in the working folder. To choose a specific save, pass `--sram "my-save.srm"`. Back up existing saves before testing another build.
- **Sound:** the original in-game audio does not need an external soundtrack. Use `--mute` for a silent run.

## Optional local dialogue dictionaries

The public kit does not distribute a Russian or Ukrainian game-script pack. If you already have compatible RWE JSON dictionaries that you are entitled to use, create `assets\locales\` **beside `BahamutLagoonRWE.exe`** (normally `target\release\assets\locales\`). Use `ru_rwe.json` for Russian, `uk_rwe.json` for Ukrainian, and `battle_rwe.json` for battle text. Start the program with the corresponding `--lang` flag. Missing entries stay in the language of the ROM. Do not upload these private packs in bug reports.

## For developers

| Workspace crate | Purpose |
| --- | --- |
| `bl-recomp` | Translates reachable 65C816 instruction blocks from the supplied image into Rust. |
| `bl-game` | Dispatches into those locally generated blocks. |
| `bl-runtime` | Implements the CPU fallback, memory bus, video and audio hardware. |
| `bl-app` | Provides the Windows window, input, settings and native audio output. |

After a successful build, you can check startup without opening a window. Use a **separate** save file:

```powershell
.\target\release\BahamutLagoonRWE.exe --rom $rom --lang uk --headless-frames 120 --mute --sram ".\target\smoke-test.srm"
```

A successful boot is not validation of a complete playthrough. If reporting a problem, give the release/tag, Windows version, ROM checksum, language and steps that reproduce it. Please do not attach a ROM, sound files, account credentials or your settings file.

## Credits

Windows port: **Santolege**. *Bahamut Lagoon* is the original game by **Square**. This independent fan project is not affiliated with or endorsed by Square Enix. The reference cartridge image uses DeJap's English translation; that translation is not part of the kit. The original game, firmware, music and third-party translations belong to their respective rights holders.
