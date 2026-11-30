use openidea_plugin::host;
use openidea_plugin::{register_plugin, Error, Invocation, Plugin};

const ACTIONS: &[(&str, &str)] = &[
    ("open", "file.openProject"),
    ("save-all", "file.save"),
    ("reload-all", "file.reloadAllFromDisk"),
    ("back", "navigate.back"),
    ("forward", "navigate.forward"),
    ("vcs", "vcs.commit"),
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
        _ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let action = ACTIONS
            .iter()
            .find_map(|(command, action)| (*command == id).then_some(*action))
            .ok_or_else(|| Error::NotFound(format!("command {id}")))?;
        host::execute_command(action, None)?;
        Ok(None)
    }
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
        let expected = [
            ("open", "file.openProject"),
            ("save-all", "file.save"),
            ("reload-all", "file.reloadAllFromDisk"),
            ("back", "navigate.back"),
            ("forward", "navigate.forward"),
            ("vcs", "vcs.commit"),
            ("pull", "vcs.pull"),
            ("push", "vcs.push"),
            ("build", "build.buildProject"),
            ("profile", "run.profile"),
        ];
        let host = MockHost::install();
        let calls = Rc::new(RefCell::new(Vec::new()));
        for (_, action) in expected {
            let calls = Rc::clone(&calls);
            host.on_command(action, move |arg| {
                assert_eq!(arg, None);
                calls.borrow_mut().push(action);
                Ok(None)
            });
        }

        let mut plugin = NewUiBuddy;
        for (command, _) in expected {
            Plugin::run_command(&mut plugin, command, &host.invocation(), None).unwrap();
        }

        let expected_actions: Vec<_> = expected.iter().map(|(_, action)| *action).collect();
        assert_eq!(*calls.borrow(), expected_actions);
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
}
