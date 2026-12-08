# New UI Buddy for OpenIDEA

Adds seven familiar IDE toolbar actions to OpenIDEA: Open Containing Folder,
Back, Forward, Switch Window, Git Pull, Git Push, and Profile. Every button can
be shown or hidden from a checkbox page under Settings › Plugins.
It is an independent implementation inspired by
[IntelliJ New UI Buddy](https://github.com/beansoft/intellij-newui-buddy).

## Requirements

- OpenIDEA with plugin API 1.18 or later.
- Permission for the high-risk `ide.commands` capability and the low-risk
  `project.read` and `events` capabilities when you install the plugin.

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

`project.read` is required for one read: the current project's root path, which
is the fallback target of **Open Containing Folder** when no editor file is
focused. The plugin never reads file contents.

`events` is a low-risk capability used only for the IDE's `settings-changed` and
`file-opened` events. When you apply the Toolbar Buttons checkboxes, or open a
file in a window, the plugin re-reads which buttons are checked for that window
and updates the toolbar. The events carry a setting key list or a file path;
the plugin reads no other event data.

The plugin declares no direct network, filesystem, process, shell, credential,
or secret access. Git operations, profiling, and showing folders in the
file manager can cause OpenIDEA to perform work only after you click the
corresponding button. Review the source in [`src/lib.rs`](src/lib.rs) before
granting the capabilities.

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
2.0; their original notices are preserved in each SVG. The Switch Window icon
is original artwork for this plugin. See [NOTICE](NOTICE),
[`icons/LICENSE.apache-2.0`](icons/LICENSE.apache-2.0), and [`COPYING`](COPYING).
JetBrains does not sponsor or endorse this plugin.
