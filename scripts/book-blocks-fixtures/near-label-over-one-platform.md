<!-- refuse: 6: a `sh` block that is `unix-only` under `on Linux and macOS:`, which is not a label: write exactly `On Linux and macOS:` -->
<!-- refuse: 12: a `powershell` block that is `windows-only` under `On linux and macos`, which is not a label: write exactly `On Windows:` -->

on Linux and macOS:

```sh,tested,unix-only
id -u
```

On linux and macos

```powershell,tested,windows-only
whoami
```
