# New UI Buddy for OpenIDEA

Adds eight familiar IDE toolbar actions to OpenIDEA: Open Containing Folder,
Back, Forward, Switch Window, Git Pull, Git Push, Profile, and Build with
Progress. Every button can be shown or hidden from a checkbox page under
Settings › Plugins. The last one paints the build's progress as a small themed
bar above the status bar.
It is an independent implementation inspired by
[IntelliJ New UI Buddy](https://github.com/beansoft/intellij-newui-buddy).

## Requirements

- OpenIDEA with plugin API 1.18 or later.
- Permission for the high-risk `ide.commands` capability and the low-risk
  `project.read` and `events` capabilities when you install the plugin.
- For the progress bar only: the optional `process:cargo`, `process:gradle` or
  `process:mvn` permission of the build tool your project uses.

## Install

After the plugin is approved by the OpenIDEA community marketplace, open
**Settings › Plugins › Plugin Marketplace**, search for **New UI Buddy**, and
install it.

To install a local build, use **Settings › Plugins › Gear menu › Install Plugin
from Disk…** and select this directory or a `.oiplugin` package.

## Usage

Click a toolbar button to run the matching built-in OpenIDEA action:

| Button | OpenIDEA action |
| --- | --- |
| Open Containing Folder | `project.revealInFinder` on the focused file |
| Back | `navigate.back` |
| Forward | `navigate.forward` |
| Switch Window | `window.next` |
| Pull | `vcs.pull` |
| Push | `vcs.push` |
| Profile | `run.profile` |
| Build with Progress | runs the project's build tool and shows its progress |

**Open Containing Folder** shows the folder of the file in the focused editor
in Explorer, Finder or the Linux file manager — it no longer asks you to open a
project, and it does not modify the project. With no focused file (a tool window
has focus, or the editor shows a scratch document without a path) it falls back
to the current project's folder, and if neither can be revealed it shows a short
warning instead of failing silently. The button appears while a project is open.

**Switch Window** cycles between the open project windows, like **Window › Next
Project Window**, so several OpenIDEA windows are one click apart.

## Show or hide buttons

Open **Settings › Plugins › New UI Buddy › Toolbar Buttons**. Each button has a
checkbox; clear one and apply the settings, and that button leaves the main
toolbar. Checked buttons come back, and the choice is kept across restarts. The
plugin reads the checkboxes through its declared settings page and updates the
toolbar's `when` clauses, so hiding a button is as immediate as any other
setting change. Like other plugin settings, a project can override the global
values, and each project window then follows its own checkboxes.

With the current OpenIDEA plugin API, contributed buttons appear on the right
side of the main toolbar, immediately before Settings; the plugin cannot choose
a different position. The plugin does not modify OpenIDEA itself.

## Build progress bar

**Build with Progress** runs the project's own build tool and paints what it is
doing in a small bar that floats just above the status bar. The bar is not
interactive, so clicks pass through it to the IDE underneath.

The plugin picks the tool from the project files:

| Files in the project | Command |
| --- | --- |
| `Cargo.toml` | `cargo build --message-format=json --color=never` |
| `build.gradle(.kts)`, `settings.gradle(.kts)`, `gradlew` | `gradle --console=plain build` |
| `pom.xml` | `mvn -B -Dstyle.color=never compile` |

**Settings › Plugins › New UI Buddy › Progress Bar** holds the options:

| Setting | Meaning |
| --- | --- |
| `progressTheme` | `mario` (default), `pacman`, or `luo-xiaohei` (also `cat`) |
| `progressWidth`, `progressHeight` | size of the floating bar in pixels: width 240–800, height 92–160 |
| `progressPercent` | show the percentage next to the build message |
| `buildTool` | `auto` (default) or `cargo`, `gradle`, `maven` |
| `buildTask` | the task to run, with optional arguments; empty means `build`, or `compile` for Maven |
| `buildArgs` | extra arguments appended to the command; quote values that contain spaces |

**Preview Progress Bar** (command palette) shows all three themes once without
building anything.

### Themes

| Theme | What the completed part looks like |
| --- | --- |
| Mario | a brick wall grows behind Mario, with a flag at the end of the run |
| Pac-Man | the dots Pac-Man has eaten stay behind him as crumbs, ghosts trailing |
| Luo Xiaohei | the cat's dark tail follows him, with lit paw prints along the way |

### Where the progress comes from

OpenIDEA does not give a plugin the progress of the IDE's own background tasks,
and a plugin cannot draw in the status bar, so the bar cannot follow the IDE's
own Build action. Instead the plugin runs the build itself and reads its
streaming output:

| Tool | One finished unit | Total |
| --- | --- | --- |
| Cargo | a compiled target, from `--message-format=json` | packages in `cargo metadata` |
| Gradle | a `> Task :…` line | tasks of a `gradle --dry-run` |
| Maven | a finished reactor module (counted when the next one starts) | modules found in the `pom.xml` files |

While the total is not known yet the bar shows an animated shimmer instead of a
made-up percentage, and a single-module Maven build keeps that shimmer because
one module has no meaningful fraction. Cancelling the task in the IDE's progress
area stops the build. A failed build turns the bar red, keeps the tool's own
error message and stays up for a moment before it hides.

The build runs in the project root with `cargo`, `gradle` or `mvn` from your
`PATH`. The plugin does not start `gradlew` or `mvnw`: OpenIDEA pins a process
grant to an absolute program and its content hash, which a project script cannot
satisfy.

## Translations

`locales/zh-CN.json` translates the button titles and the settings page for a
Chinese IDE; OpenIDEA applies it automatically, and other languages see the
English text. Add a `locales/<tag>.json` file to translate more languages.

## Permissions and security

`ide.commands` is required because each button invokes an existing OpenIDEA
command through `host::execute_command`. OpenIDEA treats this as a high-risk
capability because a plugin could otherwise invoke arbitrary IDE actions. This
plugin maps commands through a fixed list of seven action IDs; it does not accept
arbitrary action names from users, projects, or network requests.

`project.read` reads the current project's root path — the fallback target of
**Open Containing Folder** when no editor file is focused — and, for the progress
bar, whether the project holds a `Cargo.toml`, a Gradle build or a `pom.xml`,
plus the Maven `pom.xml` files it uses to count reactor modules.

`events` is a low-risk capability used only for the IDE's `settings-changed` and
`file-opened` events. When you apply the Toolbar Buttons checkboxes, or open a
file in a window, the plugin re-reads which buttons are checked for that window
and updates the toolbar. The events carry a setting key list or a file path;
the plugin reads no other event data.

The progress bar asks for three optional process permissions and uses only the
one your build needs: `process:cargo` also runs `cargo metadata`, `process:gradle`
also runs a `gradle --dry-run` to count tasks, and `process:mvn` runs the Maven
build. Refusing all three keeps the toolbar working and only **Build with
Progress** explains which permission to allow. The plugin never passes user or
project data to those commands beyond the task and arguments you typed under
Progress Bar, and it reads only their output.

The plugin declares no direct network, filesystem, shell, credential or secret
access. Git operations, profiling, showing folders in the file manager and
starting a build happen only after you click the corresponding button. Review
the source in [`src/lib.rs`](src/lib.rs) and [`src/progress.rs`](src/progress.rs)
before granting the capabilities.

## Build and test

Use Rust 1.96 or a later compatible toolchain. The crate uses edition 2024 and
targets `wasm32-wasip2`.

```sh
cargo +1.96.0 test
openidea-plugin build
openidea-plugin check .
```

The `openidea-plugin build` command creates `dist/plugin.wasm`. Install the
[OpenIDEA plugin CLI](https://github.com/l0ng-ai/openidea/blob/main/plugins/README.md)
if it is not already available.

### Publish a release

`scripts/publish.ps1` runs the release end to end: tests, wasm build, signed
package, GitHub release, and a pull request to the OpenIDEA community registry
([`l0ng-ai/openidea-plugins`](https://github.com/l0ng-ai/openidea-plugins)). It
refuses to publish unless the version is committed and pushed and `HEAD` is
`origin/main`, and it never replaces a tag or release that already exists.

```powershell
# Test, build, sign and publish.
pwsh scripts/publish.ps1 -Key ..\new-ui-buddy-publisher.key

# Stop after the signed package and its SHA-256.
pwsh scripts/publish.ps1 -SkipPublish -Key ..\new-ui-buddy-publisher.key

# Reuse the existing release and only (re)submit the registry pull request.
pwsh scripts/publish.ps1 -SkipRelease -Key ..\new-ui-buddy-publisher.key

# Validate the setup and print the steps without building or publishing.
pwsh scripts/publish.ps1 -DryRun -Key ..\new-ui-buddy-publisher.key
```

It needs `cargo` (Rust 1.96 by default, `-Toolchain` to change), the
`openidea-plugin` CLI, `git` and an authenticated `gh`. The key comes from
`-Key` or `OPENIDEA_PUBLISHER_KEY` and must stay outside the repository; create
it once with:

```sh
openidea-plugin keygen ../new-ui-buddy-publisher.key
```

Never commit publisher keys or other secrets. The `.gitignore` excludes `*.key`
and `*.oiplugin` files.

## License

The plugin source is available under the [MIT License](LICENSE).

Six toolbar icons are from JetBrains and remain under the Apache License
2.0; their original notices are preserved in each SVG. The Switch Window and
Build with Progress icons are original artwork for this plugin. See
[NOTICE](NOTICE), [`icons/LICENSE.apache-2.0`](icons/LICENSE.apache-2.0), and
[`COPYING`](COPYING).
JetBrains does not sponsor or endorse this plugin.
