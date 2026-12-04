<!-- refuse: 6: `both-shells` is not the last word of the info string: write the platform word last, after the mark -->
<!-- refuse: 12: `unix-only` is not the last word of the info string: write the platform word last, after the mark -->
<!-- refuse: 18: `windows-only` is not the last word of the info string: write the platform word last, after the mark -->
<!-- refuse: 22: a `powershell` block that is `both-shells`: write a command both shells share once, as a `sh` block -->

```sh,both-shells,tested
mimlys --version
```

On Linux and macOS:

```sh,unix-only,untested=model
mimlys run x
```

On Windows:

```powershell,windows-only,tested
whoami
```

```powershell,both-shells,tested
mimlys --version
```
