mod progress;

use openidea_plugin::host;
use openidea_plugin::{
    Context, Error, Event, Invocation, NotificationLevel, Plugin, register_plugin,
};

/// The IDE action that shows a path in Explorer, Finder or the Linux file manager.
const REVEAL_IN_FILE_MANAGER: &str = "project.revealInFinder";

/// One toolbar button: the command the IDE runs, the fixed IDE action behind it (`None`
/// for "open", which reveals a folder itself), the checkbox on the settings page that
/// shows it, and the context key its toolbar entry tests.
///
/// The context key is the negated state, so an unset key keeps the button visible: the
/// toolbar shows every button until the plugin's code has read the settings.
struct Button {
    command: &'static str,
    action: Option<&'static str>,
    show_setting: &'static str,
    hide_context: &'static str,
}

const BUTTONS: &[Button] = &[
    Button {
        command: "open",
        action: None,
        show_setting: "showOpen",
        hide_context: "hideOpen",
    },
    Button {
        command: "back",
        action: Some("navigate.back"),
        show_setting: "showBack",
        hide_context: "hideBack",
    },
    Button {
        command: "forward",
        action: Some("navigate.forward"),
        show_setting: "showForward",
        hide_context: "hideForward",
    },
    Button {
        command: "switch-window",
        action: Some("window.next"),
        show_setting: "showSwitchWindow",
        hide_context: "hideSwitchWindow",
    },
    Button {
        command: "pull",
        action: Some("vcs.pull"),
        show_setting: "showPull",
        hide_context: "hidePull",
    },
    Button {
        command: "push",
        action: Some("vcs.push"),
        show_setting: "showPush",
        hide_context: "hidePush",
    },
    Button {
        command: "build-progress",
        action: None,
        show_setting: "showBuild",
        hide_context: "hideBuild",
    },
    Button {
        command: "profile",
        action: Some("run.profile"),
        show_setting: "showProfile",
        hide_context: "hideProfile",
    },
];

#[derive(Default)]
pub struct NewUiBuddy;

impl Plugin for NewUiBuddy {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        apply_visibility()
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        if id == "open" {
            return reveal_containing_folder(ctx);
        }
        if id == "build-progress" {
            return progress::run_build(ctx);
        }
        if id == "preview-progress" {
            return progress::preview(ctx);
        }
        let action = BUTTONS
            .iter()
            .find(|button| button.command == id)
            .and_then(|button| button.action)
            .ok_or_else(|| Error::NotFound(format!("command {id}")))?;
        host::execute_command(action, None)?;
        Ok(None)
    }

    fn handle_events(&mut self, events: &[Event], _ctx: &Invocation) {
        // A settings change (each window reports it with its own window) and a file opening
        // (the first use of a window) re-read the checkboxes for that window.
        let refresh = events.iter().any(|event| match event {
            Event::FileOpened(_) => true,
            Event::Other { kind, .. } => kind == "settings-changed",
            _ => false,
        });
        if refresh {
            let _ = apply_visibility();
        }
    }
}

/// Puts one context key per button into effect: `hide<Name>` is true while the settings
/// page's `show<Name>` checkbox is cleared, and each toolbar entry reads
/// `!plugin.thridhero.new-ui-buddy.hide<Name>`.
///
/// Called from `activate` (no window, so every window picks the keys up) and from a
/// settings change or a file opening (the invoking window).
fn apply_visibility() -> Result<(), Error> {
    for button in BUTTONS {
        let visible = host::setting_bool(button.show_setting).unwrap_or(true);
        host::set_context(button.hide_context, !visible)?;
    }
    Ok(())
}

/// "Open Containing Folder": shows the folder of the focused editor's file in the desktop's
/// file manager. Without a focused file — a Welcome screen, a tool window, a scratch document
/// without a path — it falls back to the window's project folder.
fn reveal_containing_folder(ctx: &Invocation<'_>) -> Result<Option<String>, Error> {
    match reveal_target(ctx) {
        Some(path) => {
            host::execute_command(REVEAL_IN_FILE_MANAGER, Some(&path))?;
        }
        None => host::notify(
            NotificationLevel::Warning,
            "Open Containing Folder",
            "Open a file or a project to show its folder.",
        ),
    }
    Ok(None)
}

/// The path to reveal: the focused editor's file, else the window's project root. The project
/// root read needs `project.read`; without that grant the button has nothing to act on.
fn reveal_target(ctx: &Invocation<'_>) -> Option<String> {
    let editor_path = ctx
        .editor()
        .map(|editor| editor.path())
        .filter(|path| !path.is_empty());
    if let Some(path) = editor_path {
        return Some(path);
    }
    let root = ctx.project()?.root().ok()?;
    (!root.is_empty()).then_some(root)
}

register_plugin!(NewUiBuddy);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::ContextValue;
    use openidea_plugin::mock::MockHost;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn toolbar_commands_run_the_matching_openidea_actions() {
        let host = MockHost::install();
        let calls = Rc::new(RefCell::new(Vec::new()));
        for button in BUTTONS.iter().filter(|button| button.action.is_some()) {
            let calls = Rc::clone(&calls);
            host.on_command(button.action.unwrap(), move |arg| {
                assert_eq!(arg, None, "{} passes no argument", button.command);
                calls.borrow_mut().push(button.action.unwrap());
                Ok(None)
            });
        }

        let mut plugin = NewUiBuddy;
        for button in BUTTONS.iter().filter(|button| button.action.is_some()) {
            Plugin::run_command(&mut plugin, button.command, &host.invocation(), None).unwrap();
        }

        let expected: Vec<_> = BUTTONS.iter().filter_map(|button| button.action).collect();
        assert_eq!(*calls.borrow(), expected);
    }

    #[test]
    fn activation_shows_every_button_by_default() {
        let host = MockHost::install();

        Plugin::activate(&mut NewUiBuddy, &host.context("thridhero.new-ui-buddy")).unwrap();

        let keys = host.context_keys();
        for button in BUTTONS {
            assert_eq!(
                keys.get(button.hide_context),
                Some(&ContextValue::Flag(false)),
                "{} is shown without a settings value",
                button.command
            );
        }
    }

    #[test]
    fn activation_hides_the_unchecked_buttons() {
        let host = MockHost::install();
        host.set_setting("showBack", "false");
        host.set_setting("showPush", "false");

        Plugin::activate(&mut NewUiBuddy, &host.context("thridhero.new-ui-buddy")).unwrap();

        let keys = host.context_keys();
        assert_eq!(keys["hideBack"], ContextValue::Flag(true));
        assert_eq!(keys["hidePush"], ContextValue::Flag(true));
        assert_eq!(keys["hideForward"], ContextValue::Flag(false));
        assert_eq!(keys["hideProfile"], ContextValue::Flag(false));
    }

    #[test]
    fn a_settings_change_updates_the_toolbar() {
        let host = MockHost::install();
        let mut plugin = NewUiBuddy;
        Plugin::activate(&mut plugin, &host.context("thridhero.new-ui-buddy")).unwrap();

        host.set_setting("showPull", "false");
        Plugin::handle_events(
            &mut plugin,
            &[Event::Other {
                kind: "settings-changed".into(),
                data: "[\"showPull\"]".into(),
            }],
            &host.invocation(),
        );

        assert_eq!(host.context_keys()["hidePull"], ContextValue::Flag(true));
    }

    #[test]
    fn a_file_opening_refreshes_the_buttons_for_that_window() {
        let host = MockHost::install();
        let mut plugin = NewUiBuddy;
        Plugin::activate(&mut plugin, &host.context("thridhero.new-ui-buddy")).unwrap();

        host.set_setting("showOpen", "false");
        Plugin::handle_events(
            &mut plugin,
            &[Event::FileOpened("/project/src/main.rs".into())],
            &host.invocation(),
        );

        assert_eq!(host.context_keys()["hideOpen"], ContextValue::Flag(true));
    }

    #[test]
    fn the_build_button_is_gone() {
        let host = MockHost::install();
        let error =
            Plugin::run_command(&mut NewUiBuddy, "build", &host.invocation(), None).unwrap_err();
        assert_eq!(error, Error::NotFound("command build".into()));
    }

    #[test]
    fn open_reveals_the_focused_files_folder() {
        let host = MockHost::install();
        host.open_editor("/project/src/main.rs", "rust", "fn main() {}", &[]);
        let revealed = Rc::new(RefCell::new(Vec::new()));
        let calls = Rc::clone(&revealed);
        host.on_command(REVEAL_IN_FILE_MANAGER, move |arg| {
            calls.borrow_mut().push(arg.map(str::to_owned));
            Ok(None)
        });

        Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap();

        assert_eq!(
            *revealed.borrow(),
            [Some("/project/src/main.rs".to_owned())]
        );
    }

    #[test]
    fn open_falls_back_to_the_project_folder_without_a_focused_file() {
        let host = MockHost::install();
        let revealed = Rc::new(RefCell::new(Vec::new()));
        let calls = Rc::clone(&revealed);
        host.on_command(REVEAL_IN_FILE_MANAGER, move |arg| {
            calls.borrow_mut().push(arg.map(str::to_owned));
            Ok(None)
        });

        Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap();

        assert_eq!(*revealed.borrow(), [Some("/project".to_owned())]);
    }

    #[test]
    fn open_falls_back_to_the_project_folder_for_a_pathless_editor() {
        let host = MockHost::install();
        host.open_editor("", "text", "notes", &[]);
        let revealed = Rc::new(RefCell::new(Vec::new()));
        let calls = Rc::clone(&revealed);
        host.on_command(REVEAL_IN_FILE_MANAGER, move |arg| {
            calls.borrow_mut().push(arg.map(str::to_owned));
            Ok(None)
        });

        Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap();

        assert_eq!(*revealed.borrow(), [Some("/project".to_owned())]);
    }

    #[test]
    fn open_warns_when_there_is_no_file_and_no_project() {
        let host = MockHost::install();
        host.set_project_root(None);

        Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap();

        let notifications = host.notifications();
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0].level, NotificationLevel::Warning);
        assert_eq!(notifications[0].title, "Open Containing Folder");
    }

    #[test]
    fn unknown_commands_are_rejected() {
        let host = MockHost::install();
        let error =
            Plugin::run_command(&mut NewUiBuddy, "missing", &host.invocation(), None).unwrap_err();
        assert_eq!(error, Error::NotFound("command missing".into()));
    }

    #[test]
    fn permission_errors_are_returned_to_the_host() {
        let host = MockHost::install().with_capabilities(&[]);
        let error =
            Plugin::run_command(&mut NewUiBuddy, "back", &host.invocation(), None).unwrap_err();
        assert_eq!(error, Error::Denied("ide.commands".into()));
    }

    #[test]
    fn open_needs_the_command_grant_to_reveal() {
        let host = MockHost::install().with_capabilities(&[]);
        host.open_editor("/project/src/lib.rs", "rust", "", &[]);
        let error =
            Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap_err();
        assert_eq!(error, Error::Denied("ide.commands".into()));
    }

    #[test]
    fn open_warns_without_the_project_grant_and_no_focused_file() {
        let host = MockHost::install().with_capabilities(&["ide.commands"]);

        Plugin::run_command(&mut NewUiBuddy, "open", &host.invocation(), None).unwrap();

        let notifications = host.notifications();
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0].level, NotificationLevel::Warning);
    }
}
