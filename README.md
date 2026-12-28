# Diskos

![Diskos with a ring of what fills the drive and a list of what can go. Below it: one line explained with its proof, games and videos kept apart, the text for an agent, and the question before anything moves to the Recycle Bin](docs/readme.png)

Diskos is a drive advisor for Windows. It shows what fills your drive, what of it can go, and what happens if it does. It explains and you decide: out of the box it cannot delete anything.

## What it does

- **What can be made again.** Shader caches, build files, `node_modules`, downloads of npm, Rust, Gradle and others, browser caches and old temporary files.
- **A proof for each.** A folder called `target` only counts when a `Cargo.toml` is next to it. A project folder in which Git keeps something never counts.
- **Your decision.** Games, videos, downloads and big folders that no rule can explain are listed apart and are not selected.
- **Plain words.** Click a line to read what it is, what happens if it goes, how to get it back and where it is.
- **No AI and no network.** The explanations are written by hand in [`core/rules.toml`](core/rules.toml), and Diskos sends nothing about your drive anywhere.
- **Light and dark.** It follows Windows, or you pick one.

## Install

Get `Diskos-<version>-setup.exe` from the [latest release](https://github.com/kayerajava/Diskos/releases/latest) and run it. It installs for your user only and needs no administrator. You can remove it in the Windows settings like any other program.

The setup is not signed yet, so Windows may warn you. Choose **More info** and then **Run anyway**.

## With an AI agent

**Copy for my agent** puts the selected lines on the clipboard, with exact paths and the request to ask you first. Your agent then works under its own permissions.

An agent can also look for itself. `diskos-scan.exe` is in the folder of Diskos, `%LOCALAPPDATA%\Programs\Diskos`, and only reads:

| Command | What it gives |
| --- | --- |
| `diskos-scan` | Drive C: in words |
| `diskos-scan D:\` | Another drive or folder |
| `diskos-scan --json` | The same as JSON |

In the JSON, `verdict` is `again` for what can be made again and `yours` for what only you can decide.

## Move things yourself

Turn on **Let me move things myself** in the settings. It adds a button that moves what you picked to the Recycle Bin after one more question. It leaves out everything under "Your decision", and looks at every folder again right before it moves it.

This is off until you turn it on, and you use it at your own risk. The space is free once you empty the Recycle Bin.

## Build it

You need Git and [Rust](https://rustup.rs). On Windows, Rust also needs the C++ build tools of Visual Studio, and its installer offers to get them for you. The first build takes several minutes. So far Diskos has only been tested on Windows.

```sh
git clone https://github.com/kayerajava/Diskos.git
cd Diskos
cargo run --release
```

`core` reads the drive, holds the rules and has no code that changes files. `src` is the window, made with [GPUI](https://www.gpui.rs), and only `src/recycle.rs` can move something. `cargo test --workspace` runs the tests on small folders of their own.

To teach Diskos a new folder, add a rule to `core/rules.toml`. A test makes sure that it has a proof and explains itself.

A new version in `Cargo.toml` on `master` becomes a release: GitHub runs the tests, builds the setup, tries it and publishes it.

Settings are in `%APPDATA%\Diskos`.

## License and credits

Diskos is under the [MIT License](LICENSE).

The font is [Inter](https://github.com/rsms/inter), under the [SIL Open Font License](assets/fonts/OFL.txt). The icons are from the [Solar icon set](https://www.figma.com/community/file/1166831539721848736) by 480 Design, licensed under CC BY 4.0, some of them changed.

Diskos is not affiliated with Microsoft or with the makers of the programs that it lists.
