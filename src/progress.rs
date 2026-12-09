//! The themed progress overlay and the build runner behind it.
//!
//! OpenIDEA does not hand a plugin the progress of the IDE's own background
//! tasks, so the overlay follows a build this plugin starts: the command reads
//! the build tool's streaming output, turns it into a position, and posts it to
//! the `progress` overlay page. The page draws Mario, Pac-Man or Luo Xiaohei
//! at that position.

use std::cell::Cell;
use std::collections::HashSet;
use std::time::Duration;

use openidea_plugin::{Error, Invocation, NotificationLevel, Project, host};
use serde_json::{Value, json};

/// The overlay id from `plugin.toml`.
const OVERLAY: &str = "progress";
/// The context key the overlay's `when` clause reads.
const VISIBLE: &str = "progressVisible";

// One build at a time: a second click says so instead of mixing two bars.
// The wasm instance is single-threaded, so a thread-local flag is enough.
thread_local! {
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

struct BusyGuard;

impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.with(|busy| busy.set(false));
    }
}

/// Hides the overlay however the command ends, including a `?` return.
struct Overlay;

impl Overlay {
    fn show() -> Result<Self, Error> {
        host::set_context(VISIBLE, true)?;
        Ok(Self)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = host::set_context(VISIBLE, false);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Theme {
    Mario,
    PacMan,
    Cat,
}

impl Theme {
    fn read(value: Option<String>) -> Self {
        Self::parse(value.as_deref().unwrap_or_default())
    }

    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "pacman" | "pac-man" | "吃豆人" => Self::PacMan,
            "luo-xiaohei" | "luoxiaohei" | "cat" | "罗小黑" => Self::Cat,
            _ => Self::Mario,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Mario => "mario",
            Self::PacMan => "pacman",
            Self::Cat => "cat",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Mario => "Mario",
            Self::PacMan => "Pac-Man",
            Self::Cat => "Luo Xiaohei",
        }
    }
}

struct Settings {
    theme: Theme,
    show_percent: bool,
    width: u32,
    height: u32,
}

impl Settings {
    fn read() -> Self {
        let width = host::setting_number("progressWidth").unwrap_or(480.0);
        let height = host::setting_number("progressHeight").unwrap_or(104.0);
        Self {
            theme: Theme::read(host::setting_string("progressTheme")),
            show_percent: host::setting_bool("progressPercent").unwrap_or(true),
            width: width.clamp(240.0, 800.0).round() as u32,
            height: height.clamp(92.0, 160.0).round() as u32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Cargo,
    Gradle,
    Maven,
}

impl Tool {
    fn from_setting(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cargo" => Some(Self::Cargo),
            "gradle" => Some(Self::Gradle),
            "maven" | "mvn" => Some(Self::Maven),
            _ => None,
        }
    }

    fn default_task(self) -> &'static str {
        match self {
            Self::Cargo | Self::Gradle => "build",
            Self::Maven => "compile",
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Gradle => "gradle",
            Self::Maven => "mvn",
        }
    }
}

enum Outcome {
    Success,
    Failed(String),
    Cancelled,
}

/// "Build with Progress": runs the project's build tool and paints its output
/// onto the overlay.
pub fn run_build(ctx: &Invocation<'_>) -> Result<Option<String>, Error> {
    if BUSY.with(|busy| busy.replace(true)) {
        host::notify(
            NotificationLevel::Info,
            "Build with Progress",
            "A build is already running in the progress bar.",
        );
        return Ok(None);
    }
    let _busy = BusyGuard;

    let Some(project) = ctx.project() else {
        host::notify(
            NotificationLevel::Warning,
            "Build with Progress",
            "Open a project with a Cargo.toml, a Gradle build or a pom.xml first.",
        );
        return Ok(None);
    };

    let tool = match detect_tool(&project) {
        Some(tool) => tool,
        None => {
            host::notify(
                NotificationLevel::Warning,
                "Build with Progress",
                "No Cargo.toml, Gradle build or pom.xml was found in this project. \
                 Set the build tool under Settings › Plugins › New UI Buddy › Progress Bar.",
            );
            return Ok(None);
        }
    };

    let settings = Settings::read();
    let tasks = build_tasks(tool);
    let extra = split_args(&host::setting_string("buildArgs").unwrap_or_default());

    let _overlay = Overlay::show()?;
    let task = host::begin_task("Build with Progress", true);
    // The first report starts the build's longer call budget.
    post_progress(
        &settings,
        None,
        0,
        None,
        "Preparing build…",
        "running",
        None,
    );
    task.report(0, None, Some("Preparing build…"));

    match build(&project, tool, &tasks, &extra, &settings, &task) {
        Ok(Outcome::Success) => Ok(None),
        Ok(Outcome::Failed(message)) => {
            host::notify(NotificationLevel::Error, "Build failed", &message);
            Ok(None)
        }
        Ok(Outcome::Cancelled) => {
            host::notify(
                NotificationLevel::Info,
                "Build with Progress",
                "The build was cancelled.",
            );
            Ok(None)
        }
        Err(Error::Denied(capability)) => {
            host::notify(
                NotificationLevel::Warning,
                "Build with Progress",
                &format!(
                    "Grant the {capability} permission under Settings › Plugins › New UI Buddy \
                     › Permissions to run this build from the progress bar."
                ),
            );
            Ok(None)
        }
        Err(error) => {
            host::notify(
                NotificationLevel::Error,
                "Build with Progress",
                &format!("The build could not be started: {error}"),
            );
            Ok(None)
        }
    }
}

/// "Preview Progress Bar": shows the three themes once, without a build.
pub fn preview(_ctx: &Invocation<'_>) -> Result<Option<String>, Error> {
    if BUSY.with(|busy| busy.replace(true)) {
        host::notify(
            NotificationLevel::Info,
            "Preview Progress Bar",
            "A build is already running in the progress bar.",
        );
        return Ok(None);
    }
    let _busy = BusyGuard;

    let settings = Settings::read();
    let _overlay = Overlay::show()?;
    let task = host::begin_task("Preview Progress Bar", true);
    let themes = [Theme::Mario, Theme::PacMan, Theme::Cat];

    for theme in themes {
        let label = format!("Preview — {}", theme.title());
        for step in 0..=60u32 {
            if task.is_cancelled() {
                return Ok(None);
            }
            let value = f64::from(step) / 60.0;
            post_progress(
                &settings,
                Some(value),
                step,
                Some(60),
                &label,
                "running",
                Some(theme),
            );
            task.report(step, Some(60), Some(&label));
            std::thread::sleep(Duration::from_millis(45));
        }
    }

    task.report(60, Some(60), Some("Preview finished"));
    linger(
        &settings,
        Some(1.0),
        60,
        Some(60),
        "Preview finished",
        "done",
        Some(Theme::Cat),
        650,
    );
    Ok(None)
}

fn detect_tool(project: &Project) -> Option<Tool> {
    let configured = host::setting_string("buildTool").unwrap_or_default();
    if let Some(tool) = Tool::from_setting(&configured) {
        return Some(tool);
    }

    if exists(project, "Cargo.toml") {
        return Some(Tool::Cargo);
    }
    let gradle = [
        "build.gradle.kts",
        "build.gradle",
        "settings.gradle.kts",
        "settings.gradle",
        "gradlew",
        "gradlew.bat",
    ];
    if gradle.iter().any(|file| exists(project, file)) {
        return Some(Tool::Gradle);
    }
    if exists(project, "pom.xml") {
        return Some(Tool::Maven);
    }
    None
}

fn exists(project: &Project, path: &str) -> bool {
    project.exists(path).unwrap_or(false)
}

fn build_tasks(tool: Tool) -> Vec<String> {
    let configured = split_args(&host::setting_string("buildTask").unwrap_or_default());
    if configured.is_empty() {
        vec![tool.default_task().to_owned()]
    } else {
        configured
    }
}

fn build_command(tool: Tool, tasks: &[String], extra: &[String]) -> host::Command {
    let mut command = host::Command::new(tool.program());
    match tool {
        Tool::Cargo => {
            command = command.args(tasks.iter().map(String::as_str));
            command = command.args(["--message-format=json", "--color=never"]);
        }
        Tool::Gradle => {
            command = command
                .arg("--console=plain")
                .args(tasks.iter().map(String::as_str));
        }
        Tool::Maven => {
            command = command
                .args(["-B", "-Dstyle.color=never"])
                .args(tasks.iter().map(String::as_str));
        }
    }
    command.args(extra.iter().map(String::as_str))
}

fn build(
    project: &Project,
    tool: Tool,
    tasks: &[String],
    extra: &[String],
    settings: &Settings,
    task: &openidea_plugin::Task,
) -> Result<Outcome, Error> {
    let total = total_units(project, tool, tasks)?;
    let mut tracker = Tracker::new(tool, total);

    let command = build_command(tool, tasks, extra);
    let child = host::start_stream(
        &command,
        Some(project),
        Some(host::ProcessOptions {
            max_output_bytes: Some(64 * 1024 * 1024),
            buffer_bytes: Some(256 * 1024),
        }),
    )?;

    let mut stdout_tail = String::new();
    let mut stderr_tail = String::new();

    let outcome = loop {
        if task.is_cancelled() {
            let _ = child.kill();
            linger(
                settings,
                tracker.fraction(),
                tracker.done(),
                total,
                "Cancelled",
                "cancelled",
                None,
                350,
            );
            break Outcome::Cancelled;
        }

        let chunk = child.wait(150)?;
        feed(&mut tracker, &mut stdout_tail, &chunk.stdout);
        feed(&mut tracker, &mut stderr_tail, &chunk.stderr);

        post_progress(
            settings,
            tracker.fraction(),
            tracker.done(),
            total,
            &tracker.message,
            "running",
            None,
        );
        task.report(tracker.done(), total, Some(&tracker.message));

        if let Some(code) = chunk.status {
            if !stdout_tail.is_empty() {
                tracker.feed_line(stdout_tail.trim_end());
            }
            if !stderr_tail.is_empty() {
                tracker.feed_line(stderr_tail.trim_end());
            }
            if code == 0 && !tracker.failed {
                let done = tracker.done().max(1);
                task.report(done, total.or(Some(done)), Some("Build finished"));
                linger(
                    settings,
                    Some(1.0),
                    done,
                    total,
                    "Build finished",
                    "done",
                    None,
                    850,
                );
                break Outcome::Success;
            }
            let message = if tracker.message.is_empty() {
                format!("The build tool exited with code {code}.")
            } else {
                tracker.message.clone()
            };
            task.report(tracker.done(), total, Some(&message));
            linger(
                settings,
                tracker.fraction(),
                tracker.done(),
                total,
                &message,
                "failed",
                None,
                1_400,
            );
            break Outcome::Failed(message);
        }
    };

    Ok(outcome)
}

/// Keeps the final state on screen for a moment. The message is repeated: a
/// page that is still loading when the build ends would miss a single post.
fn linger(
    settings: &Settings,
    value: Option<f64>,
    done: u32,
    total: Option<u32>,
    label: &str,
    state: &str,
    theme: Option<Theme>,
    milliseconds: u64,
) {
    let mut left = milliseconds;
    while left > 0 {
        post_progress(settings, value, done, total, label, state, theme);
        let step = left.min(200);
        std::thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

fn post_progress(
    settings: &Settings,
    value: Option<f64>,
    done: u32,
    total: Option<u32>,
    label: &str,
    state: &str,
    theme: Option<Theme>,
) {
    let message = json!({
        "type": "progress",
        "theme": theme.unwrap_or(settings.theme).id(),
        "showPercent": settings.show_percent,
        "width": settings.width,
        "height": settings.height,
        "value": value.map(|value| value.clamp(0.0, 1.0)),
        "done": done,
        "total": total,
        "label": label,
        "state": state,
    });
    let _ = host::post_view_message(OVERLAY, &message.to_string());
}

fn feed(tracker: &mut Tracker, tail: &mut String, text: &str) {
    tail.push_str(text);
    loop {
        let Some(index) = tail.find(|character| character == '\n' || character == '\r') else {
            break;
        };
        let mut next = index + 1;
        if tail.as_bytes()[index] == b'\r' && tail.as_bytes().get(next) == Some(&b'\n') {
            next += 1;
        }
        let line: String = tail.drain(..next).collect();
        let line = line.trim_end_matches(|character| character == '\r' || character == '\n');
        if !line.trim().is_empty() {
            tracker.feed_line(line);
        }
    }
    // A single very long line (a cargo diagnostic, a progress redraw) must not
    // hold the whole build in memory.
    if tail.len() > 256 * 1024 {
        let keep = tail.len() - 64 * 1024;
        tail.drain(..keep);
    }
}

/// Counts finished units in the build tool's output.
struct Tracker {
    tool: Tool,
    total: Option<u32>,
    done: HashSet<String>,
    /// The module Maven is building: it counts once the next one starts.
    current: Option<String>,
    message: String,
    failed: bool,
}

impl Tracker {
    fn new(tool: Tool, total: Option<u32>) -> Self {
        Self {
            tool,
            total,
            done: HashSet::new(),
            current: None,
            message: "Building…".to_owned(),
            failed: false,
        }
    }

    fn done(&self) -> u32 {
        self.done.len().min(u32::MAX as usize) as u32
    }

    fn fraction(&self) -> Option<f64> {
        let total = self.total?;
        if total == 0 {
            return None;
        }
        Some((f64::from(self.done()) / f64::from(total)).clamp(0.0, 0.99))
    }

    fn feed_line(&mut self, line: &str) {
        match self.tool {
            Tool::Cargo => self.feed_cargo(line),
            Tool::Gradle => self.feed_gradle(line),
            Tool::Maven => self.feed_maven(line),
        }
    }

    fn feed_cargo(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.starts_with('{') {
            let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                return;
            };
            match value.get("reason").and_then(Value::as_str) {
                Some("compiler-artifact") => {
                    let package = value
                        .get("package_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let target = value
                        .pointer("/target/name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if self.done.insert(format!("{package}/{target}")) {
                        self.message = format!("Compiled {target}");
                    }
                }
                Some("build-finished") => {
                    if value.get("success").and_then(Value::as_bool) == Some(false) {
                        self.failed = true;
                    }
                }
                Some("compiler-message") => {
                    if value.pointer("/message/level").and_then(Value::as_str) == Some("error") {
                        self.failed = true;
                        if let Some(message) =
                            value.pointer("/message/message").and_then(Value::as_str)
                        {
                            self.message = message.to_owned();
                        }
                    }
                }
                _ => {}
            }
        } else if let Some(rest) = trimmed.strip_prefix("Compiling ") {
            self.message = format!("Compiling {}", rest.trim());
        } else if trimmed.starts_with("error[") || trimmed.starts_with("error:") {
            self.failed = true;
            self.message = trimmed.to_owned();
        }
    }

    fn feed_gradle(&mut self, line: &str) {
        let trimmed = line.trim();
        if let Some(task) = trimmed.strip_prefix("> Task ") {
            let task = task.trim();
            if self.done.insert(task.to_owned()) {
                self.message = format!("Running {task}");
            }
        } else if trimmed.starts_with("BUILD SUCCESSFUL") {
            self.message = "Build finished".to_owned();
        } else if trimmed.starts_with("BUILD FAILED") || trimmed.starts_with("FAILURE:") {
            self.failed = true;
            self.message = "Build failed".to_owned();
        } else if trimmed.starts_with("e: ") {
            self.failed = true;
            self.message = trimmed.to_owned();
        }
    }

    fn feed_maven(&mut self, line: &str) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("[INFO] Building ") {
            // "app 1.0.0" or "app 1.0.0 from pom.xml": the name is the unit.
            let name = rest.split_whitespace().next().unwrap_or(rest);
            if let Some(previous) = self.current.replace(name.to_owned()) {
                self.done.insert(previous);
            }
            self.message = format!("Building {name}");
        } else if let Some(rest) = trimmed.strip_prefix("[INFO] --- ") {
            // A goal of the current module: the label follows the build inside it.
            if let Some(goal) = rest.split(" @ ").next() {
                let goal = goal.split_whitespace().next().unwrap_or(goal);
                let goal = goal.rsplit(':').next().unwrap_or(goal);
                if !goal.is_empty() {
                    self.message =
                        format!("{}: {goal}", self.current.as_deref().unwrap_or("Maven"));
                }
            }
        } else if trimmed.contains("BUILD SUCCESS") {
            if let Some(last) = self.current.take() {
                self.done.insert(last);
            }
            self.message = "Build finished".to_owned();
        } else if trimmed.contains("BUILD FAILURE") {
            self.failed = true;
            self.message = "Build failed".to_owned();
        } else if let Some(error) = trimmed.strip_prefix("[ERROR] ") {
            self.failed = true;
            self.message = error.to_owned();
        }
    }
}

fn total_units(project: &Project, tool: Tool, tasks: &[String]) -> Result<Option<u32>, Error> {
    match tool {
        Tool::Cargo => cargo_total(project),
        Tool::Gradle => gradle_total(project, tasks),
        Tool::Maven => Ok(maven_total(project)),
    }
}

/// The packages cargo metadata knows: a useful denominator even though an
/// incremental build compiles only a part of them.
fn cargo_total(project: &Project) -> Result<Option<u32>, Error> {
    let command =
        host::Command::new("cargo").args(["metadata", "--format-version", "1", "--color", "never"]);
    let output = match host::run_command(&command, Some(project), None) {
        Ok(output) => output,
        Err(Error::Denied(capability)) => return Err(Error::Denied(capability)),
        Err(_) => return Ok(None),
    };
    if output.status != Some(0) {
        return Ok(None);
    }
    let Ok(value) = serde_json::from_str::<Value>(&output.stdout) else {
        return Ok(None);
    };
    Ok(value
        .get("packages")
        .and_then(Value::as_array)
        .map(|packages| packages.len().min(u32::MAX as usize) as u32))
}

/// Gradle prints one `> Task` line per task; a dry run tells how many are due.
fn gradle_total(project: &Project, tasks: &[String]) -> Result<Option<u32>, Error> {
    let mut command = host::Command::new("gradle").args(["--dry-run", "--console=plain"]);
    command = command.args(tasks.iter().map(String::as_str));
    let output = match host::run_command(&command, Some(project), None) {
        Ok(output) => output,
        Err(Error::Denied(capability)) => return Err(Error::Denied(capability)),
        Err(_) => return Ok(None),
    };
    if output.status != Some(0) {
        return Ok(None);
    }
    let mut due = HashSet::new();
    for line in output.stdout.lines().chain(output.stderr.lines()) {
        if let Some(task) = line.trim().strip_prefix("> Task ") {
            due.insert(task.trim().to_owned());
        }
    }
    Ok((!due.is_empty()).then_some(due.len() as u32))
}

/// Maven's reactor has one module per pom: read them instead of running a
/// second build just to learn the denominator. A single module gets no total:
/// the bar shows its shimmer while the one module builds, which is honest.
fn maven_total(project: &Project) -> Option<u32> {
    let mut seen = HashSet::new();
    let mut stack = vec!["pom.xml".to_owned()];
    while let Some(pom) = stack.pop() {
        if !seen.insert(pom.clone()) {
            continue;
        }
        if seen.len() > 200 {
            break;
        }
        let Ok(text) = project.read_file(&pom) else {
            continue;
        };
        for module in xml_modules(&text) {
            stack.push(resolve_module(&pom, &module));
        }
    }
    (seen.len() > 1).then_some(seen.len() as u32)
}

fn xml_modules(text: &str) -> Vec<String> {
    let mut modules = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<module") {
        let after = &rest[start + "<module".len()..];
        let Some(open) = after.find('>') else {
            break;
        };
        if !after[..open].trim().is_empty() {
            rest = &after[open + 1..];
            continue;
        }
        let body = &after[open + 1..];
        let Some(end) = body.find("</module>") else {
            break;
        };
        let module = body[..end].trim();
        if !module.is_empty() {
            modules.push(module.to_owned());
        }
        rest = &body[end + "</module>".len()..];
    }
    modules
}

fn resolve_module(parent: &str, module: &str) -> String {
    let module = module.replace('\\', "/");
    let joined = if module.ends_with(".xml") {
        match parent.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{module}"),
            None => module,
        }
    } else {
        match parent.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{module}/pom.xml"),
            None => format!("{module}/pom.xml"),
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// Splits a settings line into arguments, honouring single and double quotes.
fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            // Only inside double quotes, so Windows paths (`-Droot=C:\src`) keep
            // their backslashes.
            '\\' if quote == Some('"') => escaped = true,
            '\'' | '"' => {
                if quote == Some(character) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(character);
                } else {
                    current.push(character);
                }
            }
            character if character.is_whitespace() && quote.is_none() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            character => current.push(character),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::ContextValue;
    use openidea_plugin::mock::MockHost;

    #[test]
    fn theme_values_fall_back_to_mario() {
        assert_eq!(Theme::parse("pacman"), Theme::PacMan);
        assert_eq!(Theme::parse(" Pac-Man "), Theme::PacMan);
        assert_eq!(Theme::parse("luo-xiaohei"), Theme::Cat);
        assert_eq!(Theme::parse("cat"), Theme::Cat);
        assert_eq!(Theme::parse("罗小黑"), Theme::Cat);
        assert_eq!(Theme::parse("anything else"), Theme::Mario);
        assert_eq!(Theme::parse(""), Theme::Mario);
    }

    #[test]
    fn build_arguments_keep_quoted_values_together() {
        assert_eq!(
            split_args("--all-targets"),
            vec!["--all-targets".to_owned()]
        );
        assert_eq!(
            split_args("test --features 'a b'"),
            vec!["test".to_owned(), "--features".to_owned(), "a b".to_owned()]
        );
        assert_eq!(
            split_args(r#"--message "a \"b\" c""#),
            vec!["--message".to_owned(), "a \"b\" c".to_owned()]
        );
        assert_eq!(split_args("   "), Vec::<String>::new());
    }

    #[test]
    fn maven_modules_are_found_and_relative_paths_resolved() {
        let text =
            "<project><modules><module>core</module><module>../shared</module></modules></project>";
        assert_eq!(
            xml_modules(text),
            vec!["core".to_owned(), "../shared".to_owned()]
        );
        assert_eq!(resolve_module("pom.xml", "core"), "core/pom.xml");
        assert_eq!(resolve_module("app/pom.xml", "../shared"), "shared/pom.xml");
        assert_eq!(resolve_module("app/pom.xml", "sub"), "app/sub/pom.xml");
        assert_eq!(
            resolve_module("pom.xml", "tools/module.xml"),
            "tools/module.xml"
        );
    }

    #[test]
    fn cargo_output_counts_finished_artifacts() {
        let mut tracker = Tracker::new(Tool::Cargo, Some(4));
        tracker.feed_line("Compiling serde v1.0.0");
        assert_eq!(tracker.message, "Compiling serde v1.0.0");
        tracker.feed_line(r#"{"reason":"compiler-artifact","package_id":"serde 1.0.0","target":{"name":"serde"}}"#);
        tracker.feed_line(r#"{"reason":"compiler-artifact","package_id":"serde 1.0.0","target":{"name":"serde"}}"#);
        assert_eq!(tracker.done(), 1);
        assert_eq!(tracker.fraction(), Some(0.25));
    }

    #[test]
    fn gradle_tasks_and_success_are_understood() {
        let mut tracker = Tracker::new(Tool::Gradle, Some(2));
        tracker.feed_line("> Task :app:compileJava");
        tracker.feed_line("> Task :app:jar");
        assert_eq!(tracker.done(), 2);
        assert_eq!(tracker.fraction(), Some(0.99));
        tracker.feed_line("BUILD SUCCESSFUL in 1s");
        assert_eq!(tracker.message, "Build finished");
    }

    #[test]
    fn maven_modules_count_and_failure_are_understood() {
        let mut tracker = Tracker::new(Tool::Maven, Some(3));
        tracker.feed_line("[INFO] Building app 1.0");
        tracker.feed_line(
            "[INFO] --- maven-compiler-plugin:3.13.0:compile (default-compile) @ app ---",
        );
        assert_eq!(tracker.message, "app: compile");
        tracker.feed_line("[INFO] Building lib 1.0");
        // The first module is finished once the next one starts.
        assert_eq!(tracker.done(), 1);
        assert!((tracker.fraction().unwrap() - 1.0 / 3.0).abs() < 1e-9);
        tracker.feed_line("[INFO] BUILD FAILURE");
        assert!(tracker.failed);
        assert!((tracker.fraction().unwrap() - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn windows_paths_keep_their_backslashes_in_arguments() {
        assert_eq!(
            split_args(r#"-Droot=C:\src --file "a b""#),
            vec![
                "-Droot=C:\\src".to_owned(),
                "--file".to_owned(),
                "a b".to_owned()
            ]
        );
    }

    #[test]
    fn the_build_tool_comes_from_the_project_files_or_the_setting() {
        let host = MockHost::install();
        host.add_file("Cargo.toml", "[package]");
        let project = host.invocation().project().unwrap();
        assert_eq!(detect_tool(&project), Some(Tool::Cargo));

        // An explicit setting wins over what the project holds.
        host.set_setting("buildTool", "\"maven\"");
        assert_eq!(detect_tool(&project), Some(Tool::Maven));

        let host = MockHost::install();
        host.add_file("build.gradle.kts", "");
        assert_eq!(
            detect_tool(&host.invocation().project().unwrap()),
            Some(Tool::Gradle)
        );

        let host = MockHost::install();
        host.add_file("pom.xml", "<project/>");
        assert_eq!(
            detect_tool(&host.invocation().project().unwrap()),
            Some(Tool::Maven)
        );

        let host = MockHost::install();
        assert_eq!(detect_tool(&host.invocation().project().unwrap()), None);
    }

    #[test]
    fn the_task_defaults_to_build_or_compile() {
        let host = MockHost::install();
        assert_eq!(build_tasks(Tool::Cargo), vec!["build".to_owned()]);
        assert_eq!(build_tasks(Tool::Gradle), vec!["build".to_owned()]);
        assert_eq!(build_tasks(Tool::Maven), vec!["compile".to_owned()]);

        host.set_setting("buildTask", "\"check --all-targets\"");
        assert_eq!(
            build_tasks(Tool::Maven),
            vec!["check".to_owned(), "--all-targets".to_owned()]
        );
    }

    #[test]
    fn every_tool_gets_the_arguments_its_progress_parser_needs() {
        let tasks = vec!["build".to_owned()];
        let extra = vec!["--release".to_owned()];

        let cargo = build_command(Tool::Cargo, &tasks, &extra);
        assert_eq!(cargo.program, "cargo");
        assert_eq!(
            cargo.args,
            vec![
                "build".to_owned(),
                "--message-format=json".to_owned(),
                "--color=never".to_owned(),
                "--release".to_owned()
            ]
        );

        let gradle = build_command(Tool::Gradle, &tasks, &extra);
        assert_eq!(gradle.program, "gradle");
        assert_eq!(
            gradle.args,
            vec![
                "--console=plain".to_owned(),
                "build".to_owned(),
                "--release".to_owned()
            ]
        );

        let maven = build_command(Tool::Maven, &["compile".to_owned()], &[]);
        assert_eq!(maven.program, "mvn");
        assert_eq!(
            maven.args,
            vec![
                "-B".to_owned(),
                "-Dstyle.color=never".to_owned(),
                "compile".to_owned()
            ]
        );
    }

    #[test]
    fn appearance_settings_are_clamped_and_parsed() {
        let host = MockHost::install();
        host.set_setting("progressWidth", "120");
        host.set_setting("progressHeight", "900");
        host.set_setting("progressTheme", "\"pacman\"");
        host.set_setting("progressPercent", "false");

        let settings = Settings::read();
        assert_eq!(settings.theme, Theme::PacMan);
        assert!(!settings.show_percent);
        assert_eq!((settings.width, settings.height), (240, 160));

        let host = MockHost::install();
        let settings = Settings::read();
        assert_eq!(settings.theme, Theme::Mario);
        assert!(settings.show_percent);
        assert_eq!((settings.width, settings.height), (480, 104));
        let _ = host;
    }

    #[test]
    fn a_build_paints_the_overlay_and_hides_it_afterwards() {
        let host = MockHost::install().with_capabilities(&["project.read", "process:cargo"]);
        host.add_file("Cargo.toml", "[package]\nname = \"demo\"");

        run_build(&host.invocation()).unwrap();

        assert_eq!(
            host.context_keys()["progressVisible"],
            ContextValue::Flag(false)
        );
        let messages = host.view_messages();
        assert!(messages.iter().all(|(view, _)| view == "progress"));
        let last = messages
            .last()
            .expect("the overlay is told the build ended");
        assert!(last.1.contains("\"state\":\"done\""), "{}", last.1);
        assert!(last.1.contains("\"value\":1.0"), "{}", last.1);
        assert_eq!(host.tasks().len(), 1);
    }

    #[test]
    fn a_denied_process_permission_explains_what_to_grant() {
        let host = MockHost::install().with_capabilities(&["project.read"]);
        host.add_file("Cargo.toml", "[package]\nname = \"demo\"");

        run_build(&host.invocation()).unwrap();

        let notifications = host.notifications();
        assert_eq!(notifications.len(), 1);
        assert!(
            notifications[0].body.contains("process:cargo"),
            "{}",
            notifications[0].body
        );
        // Nothing claims the build finished, and the overlay is hidden again.
        let messages = host.view_messages();
        assert!(
            messages
                .iter()
                .all(|(_, message)| !message.contains("\"state\":\"done\""))
        );
        assert_eq!(
            host.context_keys()["progressVisible"],
            ContextValue::Flag(false)
        );
    }
}
