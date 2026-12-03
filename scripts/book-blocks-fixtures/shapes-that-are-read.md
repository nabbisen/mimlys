<!-- pass: ok: 3 pages, 4 command blocks (3 tested, 1 untested), 1 sh/powershell pairs, every block marked -->

A fence indented as a list item's text, and its twin:

1. Look:

   ```sh,tested
   mimlys status
   ```

   ```powershell,tested
   mimlys status
   ```

- A bullet, and a line of it
      that goes on, indented, as the paragraph does.

A closing fence indented four more than its opening one is the block's text:

```text
    ```
```

 ~~~sh,untested=model,unix-only
 mimlys run x
 ~~~

Three backticks that are inline code: ``` and, at the start of a line,
```a``` here.

<!-- tested -->

<!--
A comment of several lines, at the margin.
-->

```sh,tested,unix-only
id -u
```

<id> is a placeholder at the start of a line, and `<pre>` in code is only text.

An escaped directive is text: \{{#include nothing}}.

| a | b |
|---|---|
| 1 | 2 |

---
