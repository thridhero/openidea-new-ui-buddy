use openidea_plugin::host;
use openidea_plugin::{Error, Invocation, NotificationLevel, Plugin, register_plugin};

/// The IDE action that shows a path in Explorer, Finder or the Linux file manager.
const REVEAL_IN_FILE_MANAGER: &str = "project.revealInFinder";

/// Toolbar buttons that run one fixed IDE action, with no argument.
const ACTIONS: &[(&str, &str)] = &[
    ("save-all", "file.save"),
    ("back", "navigate.back"),
    ("forward", "navigate.forward"),
    ("switch-window", "window.next"),
    ("pull", "vcs.pull"),
    ("push", "vcs.push"),
    ("build", "build.buildProject"),
    ("profile", "run.profile"),
];

#[derive(Default)]
pub struct NewUiBuddy;

impl Plugin for NewUiBuddy {
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        if id == "open" {
            return reveal_containing_folder(ctx);
        }
        let action = ACTIONS
            .iter()
            .find_map(|(command, action)| (*command == id).then_some(*action))
            .ok_or_else(|| Error::NotFound(format!("command {id}")))?;
        host::execute_command(action, None)?;
        Ok(None)
    }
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
    use openidea_plugin::mock::MockHost;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn toolbar_commands_run_the_matching_openidea_actions() {
        let host = MockHost::install();
        let calls = Rc::new(RefCell::new(Vec::new()));
        for (command, action) in ACTIONS {
            let calls = Rc::clone(&calls);
            host.on_command(action, move |arg| {
                assert_eq!(arg, None, "{command} passes no argument");
                calls.borrow_mut().push(*action);
                Ok(None)
            });
        }

        let mut plugin = NewUiBuddy;
        for (command, _) in ACTIONS {
            Plugin::run_command(&mut plugin, command, &host.invocation(), None).unwrap();
        }

        let expected: Vec<_> = ACTIONS.iter().map(|(_, action)| *action).collect();
        assert_eq!(*calls.borrow(), expected);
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
            Plugin::run_command(&mut NewUiBuddy, "save-all", &host.invocation(), None).unwrap_err();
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
