# Install

mimlys is two programs that live side by side: `mimlys`, which you run, and `mimlys-worker`, which `mimlys` starts to run `run_script`, `run_wasm` and host tools. The built-in file tools run in `mimlys` itself, through a handle that reaches only the task's copy of the project. Install both in the same folder: without the worker those three cannot run, and `status` says why. A task whose model calls one of them then halts (`tool_unavailable`); put the worker beside `mimlys` and resume the task. Nothing else is installed: no service, no installer, no update by itself.

There are two ways: a ready-made archive, or building it with `cargo`. Whichever you take, check what you got before you run it.

## What you need

- **A computer** of one of the platforms in the table below. Nothing else needs installing for the archives.
- **A terminal** you are at ease in: you copy commands and read what they print.
- **For a real task, a model on this machine,** served by an engine such as llama.cpp's `llama-server` or Ollama. mimlys never downloads a model; [Your model](./model.md) says what it needs. The demo needs no model.

## The archives

Each release on [GitHub](https://github.com/nabbisen/mimlys/releases) has one archive for each platform CI tests, and a file `SHA256SUMS` that lists them:

| Your machine | Archive | Needs |
|---|---|---|
| Linux, Intel or AMD (64-bit) | `mimlys-<version>-x86_64-unknown-linux-gnu.tar.gz` | glibc 2.34 or later (Ubuntu 22.04, Debian 12 and newer) |
| Linux, Arm (64-bit) | `mimlys-<version>-aarch64-unknown-linux-gnu.tar.gz` | glibc 2.34 or later |
| macOS, Apple silicon | `mimlys-<version>-aarch64-apple-darwin.tar.gz` | macOS 11 or later |
| macOS, Intel | `mimlys-<version>-x86_64-apple-darwin.tar.gz` | macOS 11 or later; **tested under Rosetta 2 only** (the archive was run on Apple silicon, which translates it), not on an Intel Mac |
| Windows, Intel or AMD (64-bit) | `mimlys-<version>-x86_64-pc-windows-msvc.zip` | nothing more: no Visual C++ Redistributable |

Each archive holds one folder of the same name, with `mimlys`, `mimlys-worker`, `LICENSE`, `NOTICE` and `README.md`. CI unpacks each archive on the machine that built it and runs `mimlys demo --yes` from it before the release is made, so that the archive you get has already shown a task through, with no model.

To see your glibc on Linux, run `ldd --version`: its first line ends with the version.

## Download and check

Replace the version and the target with yours. The blocks download the archive and `SHA256SUMS`, check the archive against it, ask GitHub to confirm that the archive was built by this repository's workflow, and unpack it.

On Linux and macOS:

```sh,untested=install
version=0.17.1
target=x86_64-unknown-linux-gnu   # or aarch64-unknown-linux-gnu, aarch64-apple-darwin, x86_64-apple-darwin
base="https://github.com/nabbisen/mimlys/releases/download/$version"
archive="mimlys-$version-$target.tar.gz"
curl --fail --location --remote-name "$base/$archive"
curl --fail --location --remote-name "$base/SHA256SUMS"
# sha256sum on Linux, shasum on macOS; this reads only the line of your archive
if command -v sha256sum >/dev/null; then sum="sha256sum"; else sum="shasum -a 256"; fi
grep " $archive\$" SHA256SUMS | $sum -c -
gh attestation verify "$archive" --repo nabbisen/mimlys
tar -xzf "$archive"
```

On Windows:

```powershell,untested=install
$version = '0.17.1'
$target = 'x86_64-pc-windows-msvc'
$base = "https://github.com/nabbisen/mimlys/releases/download/$version"
$archive = "mimlys-$version-$target.zip"
$ProgressPreference = 'SilentlyContinue'
Invoke-WebRequest "$base/$archive" -OutFile $archive
Invoke-WebRequest "$base/SHA256SUMS" -OutFile SHA256SUMS
# this reads only the line of your archive
$expected = (Select-String -Path SHA256SUMS -Pattern ([regex]::Escape($archive))).Line.Split(' ')[0]
$actual = (Get-FileHash $archive -Algorithm SHA256).Hash
if ($actual -ne $expected) { throw "the archive does not match SHA256SUMS" }
gh attestation verify $archive --repo nabbisen/mimlys
Expand-Archive $archive -DestinationPath .
```

- **The checksum** (`sha256sum -c SHA256SUMS --ignore-missing` does the same on Linux when the file lists archives you did not download) tells you that the file is the one the release lists. It does not tell you who made the release: both files come from the same place.
- **The attestation** is the check that matters. `gh attestation verify` (the [GitHub command line](https://cli.github.com/), signed in once with `gh auth login`) confirms that GitHub recorded this very file, by its digest, as built in this repository (`--repo` names it). Only this repository's release workflow attests, and only for a tag; the command does not itself require that, so read in what it prints the workflow and the tag it found: they are the release workflow and the tag of the version you took. It exits non-zero if it cannot verify. **Do not run a program whose attestation fails.**
- **Without `gh`,** the checksum is what you have. Take the same two files from the release page in your browser, and weigh that accordingly.

Then put the two programs where your shell finds them, together:

On Linux and macOS:

```sh,untested=machine
mkdir -p ~/.local/bin
cp "mimlys-$version-$target/mimlys" "mimlys-$version-$target/mimlys-worker" ~/.local/bin/
```

On Windows:

```powershell,untested=machine
$dir = "$env:LOCALAPPDATA\Programs\mimlys"
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item "mimlys-$version-$target\mimlys.exe", "mimlys-$version-$target\mimlys-worker.exe" $dir
# add the folder to your user's PATH (this changes your user's environment; the Uninstalling page says how to take it out)
[Environment]::SetEnvironmentVariable('Path', "$([Environment]::GetEnvironmentVariable('Path', 'User'));$dir", 'User')
```

On Linux and macOS, if `mimlys --version` is not found afterwards, `~/.local/bin` is not on your `PATH` yet. On many Linux distributions the file `~/.profile` adds the folder by itself at your next login, once it exists; a terminal window opened before that may not have it. To add it yourself, one line in your shell's startup file puts it there for every new terminal:

On Linux and macOS:

```sh,untested=machine,unix-only
# bash
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
# zsh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

The archives do not hold the JavaScript interpreter that `run_script` uses. `mimlys init` offers to install it, or you install it yourself: [The JavaScript interpreter](#the-javascript-interpreter) below says where it comes from and how.

To take the programs and their folders off your machine again, see [Uninstalling](./uninstalling.md): it names what to remove, including the `PATH` entry.

Open a new terminal, and go on with [Getting started](./getting-started.md#3-check).

## If your system warns you

mimlys is **not signed** with a paid developer identity: the project does not buy one, so macOS and Windows treat the program as one they know nothing about. Both warn of any program they cannot place, and that is why the attestation above comes first: it is the check that the file is the project's. If it passed, here is what each system shows and how to go on. The words are those of Apple's and Microsoft's own pages, which were read on 2026-12-03 and describe the versions named; the wording of a dialog can change with the system, and these pages do not give every word of it.

**macOS.** Apple's page [Safely open apps on your Mac](https://support.apple.com/en-us/102445) (published 2026-05-27; it speaks of macOS Catalina and later, and its screenshots are macOS Sequoia's) says: try to open the app first so the warning appears; then open System Settings, click Privacy & Security, scroll down, and click **Open Anyway** to confirm you want to open it; when the warning appears again, click Open. Apple's [Open a Mac app from an unknown developer](https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unidentified-developer-mh40616/mac) adds that the button is available for about an hour after you try to open the app, and that you enter your login password. Neither page gives the dialog's own words.

**Windows.** Microsoft's page [SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) (dated 2026-05-04, updated 2026-08-17) says that for a file with no signature the warning is "Windows protected your PC", and that "User must choose 'Run anyway' before the app can run. Enterprise policy can prevent continuation entirely." So on a computer your employer manages, you may not be able to go on at all.

The same page says: "On Windows 11 devices, the Smart App Control feature may supersede SmartScreen Application Reputation. Smart App Control will block execution of unsigned files unless the file has a positive reputation." If Smart App Control is on, it can block mimlys with no way to go on from the warning; whether to change that setting is your decision about your machine, and the book does not make it for you.

Microsoft's [Microsoft Defender SmartScreen](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/) page (2026-11-03) adds that SmartScreen "doesn't protect against malicious files on internal locations or network shares": it is a check of downloads, not a proof of anything.

On Linux there is nothing to do here.

## The other way: build it

```sh,untested=install,both-shells
cargo install mimlys --locked
```

This builds what crates.io holds for the version. That is what a maintainer uploaded, and nothing ties it to the release's signed tag but the maintainers' own procedure ([Landing and releasing](./maintainers/releasing.md)); of the two ways, only the archive has an attestation that you can check.

You need a Rust toolchain (version 1.97 or later, from [rustup.rs](https://rustup.rs)) and a C compiler (on Windows, the Visual Studio Build Tools), and the build takes a while: Wasmtime is large. `--locked` builds with the dependency versions this release was tested with; without it every dependency is resolved to whatever is newest on the day you install. `cargo` puts both programs in `~/.cargo/bin` (`%USERPROFILE%\.cargo\bin`), together. It does not install the JavaScript interpreter either: the next section does.

## The JavaScript interpreter

`run_script` runs JavaScript in a WebAssembly sandbox. Neither way of installing holds the interpreter, so that nothing is downloaded behind your back; `mimlys init` offers it, and this command installs it:

```sh,untested=install,both-shells
mimlys interpreters install javascript
```

It is a pinned QuickJS build, downloaded and checked against its SHA-256 before it is stored under your data directory. `mimlys interpreters list` shows what is installed.

Offline, give the file with `--from FILE`. The file is the module that `interpreters install` downloads, `qjs-wasi.wasm`, and the command prints the address it takes it from as it downloads: `downloading https://github.com/quickjs-ng/quickjs/releases/download/v0.17.0/qjs-wasi.wasm`. On a machine that has the network, fetch the file from that address (a browser will do), and bring it to the machine that has none. `--from` checks the file against the same SHA-256 as a download, and refuses one that differs. Here the file is in the folder you run the commands in:

```sh,tested,both-shells
mimlys interpreters list
mimlys interpreters install javascript --from qjs-wasi.wasm
mimlys interpreters list
```

[Configuration](./reference/configuration.md) says which interpreters mimlys knows and how a language is configured.

## What next

[Getting started](./getting-started.md) takes you from here to a first change in your own project. To leave again, see [Uninstalling](./uninstalling.md); to move to a newer release, [Upgrading](./upgrading.md).
