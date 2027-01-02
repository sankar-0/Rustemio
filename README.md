<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/logo-light.png">
  <img src="docs/logo-dark.png" width="420" alt="Rustemio">
</picture>

### Movies and series, without the weight.

A native Windows player on Stremio's open source core. It races sources to start fast,<br>gives you full control of subtitles, and has no browser inside.

<br>

[![Version](https://img.shields.io/github/v/release/sankar-0/Rustemio?style=for-the-badge&label=version&labelColor=16171c&color=e9ebf1)](https://github.com/sankar-0/Rustemio/releases/latest)
![Rust](https://img.shields.io/badge/core-native%20rust-9aa1b5?style=for-the-badge&logo=rust&logoColor=white&labelColor=16171c)
![Windows](https://img.shields.io/badge/windows-64--bit-5d6477?style=for-the-badge&labelColor=16171c)
![Languages](https://img.shields.io/badge/languages-english%20%2B%20arabic-3c4152?style=for-the-badge&labelColor=16171c)

<br>

[**Download**](https://github.com/sankar-0/Rustemio/releases/latest/download/RustemioSetup.exe) ·
[Features](#features) ·
[Install](#install) ·
[Shortcuts](#shortcuts) ·
[Privacy](#privacy) ·
[Build](#build) ·
[العربية](README.ar.md)

<br>

<img src="docs/home.png" alt="Home page with a featured film, streaming services and popular movies">

<br><br>

</div>

> [!NOTE]
> Rustemio is an independent project. It is not made by or affiliated with Stremio, and it hosts no content: what you can play depends on the add-ons you install.

## Features

<table>
<tr>
<td width="50%" valign="top">

### Starts fast
Several sources are tried at once and the first one that really delivers plays. The next click is prepared before you make it, and sources that can start quickly are marked **Ready**.

</td>
<td width="50%" valign="top">

### Subtitles your way
Font, colour, size, height, outline, shadow and box, or load a font file of your own. Drag your subtitle sources into order, and fix timing by picking the line you just heard. If the file only has English inside, AI turns it into Arabic while you watch, already in sync.

</td>
</tr>
<tr>
<td valign="top">

### Search that understands
Type a title in any spelling, in English or Arabic. Forgot the name? Describe the story instead.

</td>
<td valign="top">

### Made for binge watching
Skip intros and recaps, jump to the next episode, and open the episode list without leaving the player.

</td>
</tr>
<tr>
<td valign="top">

### More than a list
Browse by streaming service, film series or cast, and see where a title is streaming in your country. Sign in with Stremio to bring your add-ons, or press Install on an add-on site.

</td>
<td valign="top">

### Looks like you want
Nine layouts, eight colour themes, your own accent colour, and a full right-to-left interface in Arabic.

</td>
</tr>
</table>

It works with Stremio add-ons, and with your Stremio account if you want your library in sync. Optional features each have a switch in Settings.

<div align="center">
<img src="docs/details.png" alt="A film's page with its cast and where to watch it">
<br><br>
<img src="docs/subtitles.png" width="49%" alt="Subtitle settings with sources in order"> <img src="docs/layouts.png" width="49%" alt="Ready layouts">
</div>

## Install

1. Download [**RustemioSetup.exe**](https://github.com/sankar-0/Rustemio/releases/latest/download/RustemioSetup.exe) and run it. It needs no admin rights and nothing else on the PC.
2. Pick a language. It starts in English, with Arabic one click away.

The installer is not code signed, so Windows may warn about an unknown publisher. New versions show up inside the app, which checks each download against its published SHA-256 before running it. Turn the notice off, or beta versions on, in **Settings → Updates**.

### Phones and televisions with Android

One file for both: [**Rustemio.apk**](https://github.com/sankar-0/Rustemio/releases/latest/download/Rustemio.apk), for Android 7 or later. On a television, enter the code **1652546** in the Downloader app; on a phone, open the link (or [aftv.news/1652546](https://aftv.news/1652546)) and allow the browser to install apps. It plays torrents and direct links by itself, follows the remote, and joins the same watch parties. To update, install the newest file over the old one.

## Shortcuts

| Key | Action | Key | Action |
|:--|:--|:--|:--|
| <kbd>Space</kbd> | Play or pause | <kbd>S</kbd> | Subtitles |
| <kbd>←</kbd> <kbd>→</kbd> | Seek | <kbd>G</kbd> | Subtitle sync |
| <kbd>↑</kbd> <kbd>↓</kbd> | Volume | <kbd>A</kbd> | Audio track |
| <kbd>Enter</kbd> | Skip intro, or next episode | <kbd>[</kbd> <kbd>]</kbd> | Speed |
| <kbd>E</kbd> | Episode list | <kbd>M</kbd> | Mute |
| <kbd>N</kbd> | Next episode | <kbd>F</kbd> | Full screen |

## Privacy

Settings, library and sign-in stay in the `data` folder beside the app. Some features ask outside services:

| Feature | Who gets what |
|:--|:--|
| Title search | IMDb, TMDB and your add-ons get the search text |
| Story search | Wikipedia gets the text; Arabic text may go to Google Translate |
| Services, similar titles, where to watch | JustWatch gets the title and your country code |
| AI Arabic subtitles | Google Translate gets the text of the English subtitle. With your own Gemini key, Google Gemini gets it too, along with the title, and may use it to improve its products on the free plan |
| Skip intro | introdb.app and theintrodb.org get the IMDb id, season and episode |
| Updates | GitHub is asked for the list of releases |

Never share `data\store\profile.json`: it holds your session.

## Build

<details>
<summary>Building from source</summary>

<br>

You need rustup with the `stable-x86_64-pc-windows-gnu` toolchain.

1. Put Thmanyah Serif Display (Medium, Bold and Black, `.otf`) in `assets\fonts`. Its licence allows embedding but not sharing the files, so they are not in this repository.
2. Put `libmpv-2.dll`, `stremio-runtime.exe` and `server.js` in `engine`, or have Stremio installed for the first build.
3. Run:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

The app and its installer end up in `dist`.

To publish, raise `version` in `Cargo.toml` (`0.3.0-beta.1` is a beta), write `releases/<version>.md` in English, then `---`, then Arabic, build, and run `node tools/release.js`.

</details>

## Credits

Built on [stremio-core](https://github.com/Stremio/stremio-core) and [mpv](https://mpv.io). `stremio-runtime.exe` and `server.js` belong to Stremio and are not open source. Service logos and film artwork belong to their owners.
