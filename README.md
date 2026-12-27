# Diskos

![Diskos with a ring of what fills the drive on the left and a list of what can go on the right](docs/readme.png)

Diskos shows what fills your drive, what of it can go, and what happens if it does. It explains and you decide: out of the box it cannot delete anything.

## What it does

- **It finds what can be made again.** Shader caches, build files, `node_modules`, downloads of npm, Rust, Gradle and others, browser caches and old temporary files.
- **It needs a proof.** A folder called `target` only counts when a `Cargo.toml` is next to it, and `node_modules` only when a lock file says which versions to bring back. Every line shows its proof.
- **It leaves your decisions to you.** Games, videos, downloads and big folders that no rule can explain are listed apart from the rest and are not selected.
- **It explains in plain words.** Click a line to read what it is, what happens if it goes, how to get it back and where it is.
- **It works without AI and without a network.** The explanations are written by hand in [`core/rules.toml`](core/rules.toml), and nothing about your drive leaves your computer.

It follows the light or dark mode of Windows.

## With an AI agent

**Copy for my agent** puts the selected lines on the clipboard, with exact paths and the request to ask you first. Your agent then works under its own permissions.

An agent can also look for itself. `diskos-scan.exe` is installed next to Diskos and only reads:

```sh
diskos-scan            # C:\ in words
diskos-scan D:\ --json # another drive or folder, as JSON
```

In the JSON, `verdict` is `again` for what can be made again and `yours` for what only you can decide.

## Moving things yourself

In the settings you can turn on **Let me move things myself**. It adds a button that moves what you picked to the Recycle Bin after one more question. It skips your own files, and looks at every folder again right before it moves it. This is off until you turn it on, and you use it at your own risk. The space is free once you empty the Recycle Bin.

## Install

Get `Diskos-<version>-setup.exe` from the [latest release](https://github.com/kayerajava/Diskos/releases/latest) and run it. It installs for your user only and needs no administrator. You can remove it in the Windows settings like any other program.

The setup is not signed yet, so Windows may warn you. Choose **More info** and then **Run anyway**.

## Build it

You need Git and [Rust](https://rustup.rs). On Windows, Rust also needs the C++ build tools of Visual Studio, and its installer offers to get them for you. The first build takes several minutes. Diskos has only been tested on Windows.

```sh
git clone https://github.com/kayerajava/Diskos.git
cd Diskos
cargo run --release
```

`core` reads the drive and holds the rules, and has no code that changes files. `src` is the window, made with [GPUI](https://www.gpui.rs). The only code that can move something is in `src/recycle.rs`. `cargo test --workspace` runs the tests on small folders of their own.

To teach Diskos a new folder, add a rule to `core/rules.toml`. A test makes sure that it has a proof and explains itself.

Settings are in `%APPDATA%\Diskos`.

## License

[MIT](LICENSE). The font is [Inter](https://rsms.me/inter/) under the [SIL Open Font License](assets/fonts/OFL.txt).
