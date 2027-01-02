# Uninstalling

Leaving mimlys cleanly takes four things, in this order: stop anything running, **on Windows remove the permissions mimlys gave its sandbox**, remove the programs, and remove what mimlys stored. mimlys has no installer and no service, so there is no uninstaller: this page is the list. Every block here changes your own machine's folders beyond mimlys's own, so none is run by the book's tests (`untested=machine`): read each before you run it.

Before you delete anything you want to keep: `mimlys promote` has already put what you approved into your projects, and nothing else of yours is in mimlys's folders. **Tasks, their workspaces and their snapshots are deleted with the data directory**, and so is every backup a promotion made. Copy the data directory first if you may want them (copying it while mimlys is not running is a complete backup).

## 1. Stop what runs

First note the data directory in use: `mimlys status` shows it (step 4 needs it, and it is not the default one if your configuration names another `data_dir`). Then stop the daemon:

```sh,untested=machine,both-shells
mimlys status
mimlys daemon stop
```

`daemon stop` pauses running tasks at their next boundary, lists them (and the ones that waited in line), and ends the daemon. Nothing resumes by itself. If no daemon runs, it says so.

## 2. Windows: remove the sandbox's permissions first

On Windows, mimlys runs its worker in an AppContainer: a restricted identity that the system makes for it. For the worker to read the programs and folders it needs, and to write where a task works, mimlys adds a **permission for that identity to the access list of those folders**:

- **read and execute** on its own programs and folders, and on the toolchain folders you declared (a host tool's `read_paths`, granted with `mimlys toolchain grant`);
- **read, write, execute and delete** on the workspaces and the temporary folder, while a task uses them.

The ones on the toolchain folders you declared are written on **your folders**, outside mimlys's own. Deleting mimlys's program and data does not remove them: they would stay on your folders, naming an identity that does not exist.

`mimlys toolchain revoke --all` removes every one: the permissions mimlys's own folders hold and those on the declared read paths (found by a bounded scan if the record of them was lost), the entries of every task (found on disk), and then the container's profile and the record. It lists what it will remove and asks; `--yes` answers. **Run it before you delete anything else**, because it needs the data directory's record and mimlys itself to find them. mimlys applies the entries of its own folders again at its next start, so this is the last mimlys command you run. With a daemon running it stops the daemon first, as `daemon stop` does.

```sh,untested=machine,both-shells
mimlys toolchain revoke --all
```

On Linux and macOS nothing was changed outside the data directory by this, and the command says so; skip to step 3. On Windows the command reports each entry it removed and each it could not. If it could not clean a path, it exits 1 and prints the same list: fix the cause (a folder you have moved or locked) and run it again, which retries exactly those.

## 3. Remove the programs

If you installed an archive, delete the two files where you put them. If you used `cargo`, `cargo uninstall mimlys` removes both.

On Linux and macOS:

```sh,untested=machine
rm -f ~/.local/bin/mimlys ~/.local/bin/mimlys-worker   # where you put them
cargo uninstall mimlys                                  # only if you installed with cargo
```

On Windows:

```powershell,untested=machine
Remove-Item "$env:LOCALAPPDATA\Programs\mimlys" -Recurse   # where you put them
cargo uninstall mimlys                                      # only if you installed with cargo
```

If you added the programs' folder to your user's `PATH`, take it out of the list (Windows: Settings, System, About, Advanced system settings, Environment Variables, the user's `Path`).

## 4. Remove what mimlys stored

Three places of mimlys's own, and no other:

| | Linux | macOS | Windows |
|---|---|---|---|
| **The data directory:** the store, workspaces, snapshots, interpreters, logs (or where `runtime.data_dir` points) | `$XDG_DATA_HOME/mimlys` when set, else `~/.local/share/mimlys` | `~/Library/Application Support/mimlys` | `%LOCALAPPDATA%\mimlys` |
| **Your configuration** | `$XDG_CONFIG_HOME/mimlys` when set, else `~/.config/mimlys` | `~/Library/Application Support/mimlys` (the same folder as the data) | `%APPDATA%\mimlys` |
| **The registry of running runtimes:** a few small files | `$XDG_RUNTIME_DIR/mimlys` when that variable is set (the system clears it when you log out), else `run/` inside the default data directory above | `~/Library/Application Support/mimlys/run` | `%LOCALAPPDATA%\mimlys\run` |

A file named by `--config` or `MIMLYS_CONFIG` is wherever you put it. On macOS with an Xcode selected, the system's `xcrun` cache in your temporary directory holds entries that mimlys asked for: it is the system's own file, shared with every developer tool, and you may leave it.

On Linux and macOS:

```sh,untested=machine
rm -rf ~/.local/share/mimlys ~/.config/mimlys     # Linux (under $XDG_DATA_HOME and $XDG_CONFIG_HOME when you set them)
rm -rf ~/Library/Application\ Support/mimlys       # macOS
```

On Windows:

```powershell,untested=machine
Remove-Item "$env:LOCALAPPDATA\mimlys" -Recurse -Force
Remove-Item "$env:APPDATA\mimlys" -Recurse -Force
```

The registry is inside the default data directory, so the commands above remove it with that directory.

It is not inside a data directory that `runtime.data_dir` names, and not on Linux when `$XDG_RUNTIME_DIR` is set (the system clears that folder when you log out): see [The registry](./reference/storage.md#the-registry). If your configuration names another `data_dir`, remove that one as well (the one you noted in step 1). What each folder holds is in [Storage](./reference/storage.md).

Projects you worked on are untouched by all of this, and so are the folders you made yourself, such as a model's files: mimlys never downloaded one.

On Windows, the sandbox's profile (`%LOCALAPPDATA%\Packages\mimlys-<hash>`) is deleted by step 2's command. Without it, the system keeps the profile until you remove it: that is why step 2 comes first.
