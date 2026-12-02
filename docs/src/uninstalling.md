# Uninstalling

Leaving mimlys cleanly takes four things, in this order: stop anything running, **on Windows remove the permissions mimlys gave its sandbox**, remove the programs, and remove what mimlys stored. mimlys has no installer and no service, so there is no uninstaller: this page is the list. Every block here changes your own machine's folders beyond mimlys's own, so none is run by the book's tests (`untested=machine`): read each before you run it.

Before you delete anything you want to keep: `mimlys promote` has already put what you approved into your projects, and nothing else of yours is in mimlys's folders. **Tasks, their workspaces and their snapshots are deleted with the data directory**, and so is every backup a promotion made. Copy the data directory first if you may want them (copying it while mimlys is not running is a complete backup).

## 1. Stop what runs

```sh,untested=machine
mimlys daemon stop
```

```powershell,untested=machine
mimlys daemon stop
```

`daemon stop` pauses running tasks at their next boundary, lists them (and the ones that waited in line), and ends the daemon. Nothing resumes by itself. If no daemon runs, it says so.

## 2. Windows: remove the sandbox's permissions first

On Windows, mimlys runs its worker in an AppContainer: a restricted identity that the system makes for it. For the worker to read the programs and folders it needs, mimlys adds a **read permission for that identity to the access list of those folders**: its own, the toolchain folders you declared with `mimlys toolchain grant`, and a task's workspace while it is used. The ones on the toolchain folders you declared are written on **your folders**, outside mimlys's own. Deleting mimlys's program and data does not remove them: they would stay on your folders, naming an identity that no longer exists.

`mimlys toolchain revoke --all` removes every one: the permissions mimlys's own folders hold and those on the declared read paths (found by a bounded scan if the record of them was lost), the entries of every task (found on disk), and then the container's profile and the record. It lists what it will remove and asks; `--yes` answers. **Run it before you delete anything else**, because it needs the data directory's record and mimlys itself to find them. With a daemon running it stops the daemon first, as `daemon stop` does.

```sh,untested=machine
mimlys toolchain revoke --all
```

```powershell,untested=machine
mimlys toolchain revoke --all
```

On Linux and macOS nothing was changed outside the data directory by this, and the command says so; skip to step 3. On Windows, if it reports a path it could not clean, it exits 1 and prints the same list: fix the cause (a folder you have moved or locked) and run it again.

## 3. Remove the programs

If you installed an archive, delete the two files where you put them. If you used `cargo`, `cargo uninstall mimlys` removes both.

```sh,untested=machine
rm -f ~/.local/bin/mimlys ~/.local/bin/mimlys-worker   # where you put them
cargo uninstall mimlys                                  # only if you installed with cargo
```

```powershell,untested=machine
Remove-Item "$env:LOCALAPPDATA\Programs\mimlys" -Recurse   # where you put them
cargo uninstall mimlys                                      # only if you installed with cargo
```

If you added the programs' folder to your user's `PATH`, take it out of the list (Windows: Settings, System, About, Advanced system settings, Environment Variables, the user's `Path`).

## 4. Remove what mimlys stored

Three places, and no other:

| | Linux | macOS | Windows |
|---|---|---|---|
| **The data directory:** the store, workspaces, snapshots, interpreters, logs (or where `runtime.data_dir` points) | `~/.local/share/mimlys` | `~/Library/Application Support/mimlys` | `%LOCALAPPDATA%\mimlys` |
| **Your configuration** | `~/.config/mimlys` | `~/Library/Application Support/mimlys` (the same folder as the data) | `%APPDATA%\mimlys` |
| **The registry of running runtimes:** a few tiny files | `$XDG_RUNTIME_DIR/mimlys` (the system clears that folder when you log out) | `~/Library/Application Support/mimlys/run` (inside the data directory) | `%LOCALAPPDATA%\mimlys\run` (inside the data directory) |

```sh,untested=machine
rm -rf ~/.local/share/mimlys ~/.config/mimlys     # Linux
rm -rf ~/Library/Application\ Support/mimlys       # macOS
```

```powershell,untested=machine
Remove-Item "$env:LOCALAPPDATA\mimlys" -Recurse
Remove-Item "$env:APPDATA\mimlys" -Recurse
```

If your configuration names another `data_dir`, remove that one; `mimlys status` shows the data directory in use, before you remove it. Projects you worked on are untouched by all of this, and so are the folders you made yourself, such as a model's files: mimlys never downloaded one.

On Windows, the sandbox's profile (`%LOCALAPPDATA%\Packages\mimlys-<hash>`) is deleted by step 2's command. Without it, the system keeps the profile until you remove it: that is why step 2 comes first.
