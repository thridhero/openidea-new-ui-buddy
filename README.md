# New UI Buddy for OpenIDEA

Adds ten familiar IDE toolbar actions to OpenIDEA: Open, Save All, Reload All
from Disk, Back, Forward, Version Control, Git Pull, Git Push, Build Project,
and Profile. It is an independent implementation inspired by
[IntelliJ New UI Buddy](https://github.com/beansoft/intellij-newui-buddy).

## Requirements

- OpenIDEA with plugin API 1.18 or later.
- Permission for the high-risk `ide.commands` capability when you install the
  plugin.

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
| Open | `file.openProject` |
| Save All | `file.save` |
| Reload All from Disk | `file.reloadAllFromDisk` |
| Back | `navigate.back` |
| Forward | `navigate.forward` |
| Version Control | `vcs.commit` |
| Pull | `vcs.pull` |
| Push | `vcs.push` |
| Build Project | `build.buildProject` |
| Profile | `run.profile` |

With the current OpenIDEA plugin API, contributed buttons appear on the right
side of the main toolbar, immediately before Settings; the plugin cannot choose
a different position. The plugin does not modify OpenIDEA itself.

## Permissions and security

`ide.commands` is required because each button invokes an existing OpenIDEA
command through `host::execute_command`. OpenIDEA treats this as a high-risk
capability because a plugin could otherwise invoke arbitrary IDE actions. This
plugin maps commands through a fixed list of ten action IDs; it does not accept
arbitrary action names from users, projects, or network requests.

The plugin declares no direct network, filesystem, process, shell, credential,
or secret access. Git operations, builds, profiling, and project opening can
cause OpenIDEA to perform work only after you click the corresponding button.
Review the source in [`src/lib.rs`](src/lib.rs) before granting the capability.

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

### Signed release package

Create a publisher key outside the repository and keep it private:

```sh
openidea-plugin keygen ../new-ui-buddy-publisher.key
openidea-plugin build
openidea-plugin pack . \
  --key ../new-ui-buddy-publisher.key \
  --publisher thridhero
openidea-plugin check thridhero.new-ui-buddy-0.2.2.oiplugin
```

Never commit publisher keys or other secrets. The `.gitignore` excludes
`*.key` and `*.oiplugin` files.

## License

The plugin source is available under the [MIT License](LICENSE).

The ten toolbar icons are from JetBrains and remain under the Apache License
2.0; their original notices are preserved in each SVG. See [NOTICE](NOTICE),
[`icons/LICENSE.apache-2.0`](icons/LICENSE.apache-2.0), and
[`COPYING`](COPYING). JetBrains does not sponsor or endorse this plugin.
