<p align="center"><img src="assets/icon.png" width="128" alt="MiniClaude"></p>
<h1 align="center">MiniClaude</h1>
<p align="center">Snow, snowmen and a tiny Claude living on your Windows desktop.<br>
<a href="README.ru.md">Читать по-русски</a></p>

<p align="center"><img src="assets/preview.png" alt="MiniClaude in action"></p>

> Fan project by Zer1x. Not made, endorsed or supported by Anthropic.

## What it does

- **Snow** settles on your windows, on the ground and on Claude's hat. Drag a window and its snow goes along.
- **Mini Claude** walks around, jumps between windows, builds snowmen, shovels snow, rides a sled, skates, a snowboard and a tube.
- **Snowballs**: throw one at him and he may throw it back. Up to five friends can join.
- **Snow forts** to hide behind, and you choose where building is allowed.
- **Holiday**: a tree to decorate, a daily gift with a new hat, window lights, New Year countdown and fireworks.
- **Dances to music**. It only reads the volume level and never records sound.
- **Stays out of the way**: hides in full-screen games, per-app rules, eco mode on battery.
- **Stream mode**: only you see the snow, recordings and streams do not.
- **Your own phrases**, English and Russian.

About 20 MB of memory and 1-2% CPU on a recent laptop with two screens. Written in Rust, one file, no installer.

## Install

1. Download `MiniClaude.zip` from the [Releases](https://github.com/Danilv276/MiniClaude/releases/latest) page and unpack it.
2. Run `MiniClaude.exe`. Settings open on the first launch.

The program is not code-signed, so Windows SmartScreen may warn you: choose **More info → Run anyway**.
If **Smart App Control** is on, Windows blocks unsigned programs completely and MiniClaude will not start.

Windows 10 (2004 or newer) or Windows 11, 64-bit.

## Controls

| Action | How |
|---|---|
| Settings / menu | Left / right click on the tray icon |
| Throw a snowball | Grab one from the pile at the bottom and fling it |
| Build a snowman | Scoop snow, roll it to grow, stack three balls |
| Grab snow over apps | Hold `Ctrl` |
| Pet or move Claude | Click or drag him |
| Ask for something | Right click on Claude or a friend |

## Privacy

No accounts, no tracking. The only network request asks GitHub for the latest version number, at start and once a day. Turn it off in **Settings → About**. Updates are never downloaded or installed automatically.

## Build from source

Install [Rust](https://rustup.rs) with the MSVC toolchain, then:

```
cargo test --release
cargo build --release
```

The only dependency is `windows-sys`.

## License

[MIT](LICENSE). Claude and the Claude character belong to Anthropic.
