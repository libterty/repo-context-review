//! Argument parsing and cross-validation. The checks and their order follow `main()` in
//! the Python helper, and so do the messages, except for errors clap raises itself.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{CommandFactory, Parser, ValueEnum};

use crate::draft::{self, DraftKind};
use crate::kb::Use;
use crate::tickets;

pub const PROGRAM: &str = "repo-context-review";
pub const TERM_LENGTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Mode {
    Map,
    Trace,
    Review,
    Install,
    SyncProfiles,
    ListProfiles,
    Diagram,
    CheckDraft,
    CheckFindings,
    KbCheck,
}

/// How much the inspection does. Each level only adds to the one before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    /// The default report.
    #[default]
    Basic,
    /// Adds a top-level `plan` key; later releases add more local-only keys.
    Advanced,
}

/// Inspect a Git snapshot locally, or install the command adapters.
#[derive(Debug, Parser)]
#[command(name = PROGRAM, version, args_override_self = true)]
pub struct Cli {
    #[arg(value_enum)]
    mode: Mode,
    /// Symbol or event for `trace`; `user` or `project` for `install`; the checkout for
    /// `sync-profiles` (default: the current Git root); the checkout or skill folder for
    /// `list-profiles` (default: where `review` looks); the file for `diagram` (default:
    /// standard input, also `-`); the draft for `check-draft` and the answer for `kb-check` (default: standard input, also `-`); the findings file for `check-findings` (required).
    name: Option<String>,
    /// Review the commits since the merge base with REF; for `check-draft`, the full SHA of
    /// the commit to look names up at when the head does not have them.
    #[arg(long, value_name = "REF", conflicts_with_all = ["staged", "worktree"])]
    base: Option<OsString>,
    /// Review the index against HEAD.
    #[arg(long, conflicts_with = "worktree")]
    staged: bool,
    /// Review tracked files in the working tree against HEAD.
    #[arg(long)]
    worktree: bool,
    /// Commit to inspect (default HEAD); for `check-draft`, the full SHA of the reviewed commit.
    #[arg(long, value_name = "REF")]
    head: Option<OsString>,
    /// Extra search term; repeatable.
    #[arg(long, value_name = "TERM")]
    term: Vec<String>,
    /// Ticket URL to read in a browser during review; repeatable.
    #[arg(long, value_name = "URL")]
    ticket: Vec<String>,
    /// Directory to list first.
    #[arg(long, default_value = "")]
    focus: String,
    /// Items per list (default 24).
    #[arg(
        long,
        value_name = "1..200",
        value_parser = clap::value_parser!(u16).range(1..=200)
    )]
    limit: Option<u16>,
    /// Inspection plan for map, trace and review (default basic).
    #[arg(long, value_enum, value_name = "PLAN")]
    plan: Option<Plan>,
    /// Draw `diagram` with ASCII characters only.
    #[arg(long)]
    ascii: bool,
    /// `review` only: list the rules of this profile file instead of finding profiles by remote.
    #[arg(long, value_name = "PATH")]
    profile: Option<OsString>,
    /// `check-draft` only: which body FILE is.
    #[arg(long, value_enum, value_name = "KIND")]
    kind: Option<DraftKind>,
    /// `check-draft` and `check-findings`: the saved output of `repo-context-review-kb`. The
    /// draft fails when it repeats or points at an item the knowledge base returned; the
    /// findings file fails when its free text repeats one or an evidence citation names none.
    /// `check-draft` takes one; `check-findings` takes one per saved output.
    #[arg(long, value_name = "FILE")]
    kb: Vec<OsString>,
    /// `map`, `trace`, `review`: print the knowledge base request for this inspection instead of
    /// the report. Reads the trusted knowledge base config; never contacts the network.
    #[arg(long)]
    kb_request: bool,
    /// `kb-check` only: the HTTP status of the knowledge base answer.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(100..=599))]
    status: Option<u16>,
    /// `kb-check` only: the exit code of the transport (curl) when it got no answer.
    #[arg(long, value_name = "CODE", value_parser = clap::value_parser!(u8).range(1..=255))]
    transport_error: Option<u8>,
    /// `kb-check` only: the request body the answer is for.
    #[arg(long, value_name = "FILE")]
    request: Option<OsString>,
    /// `kb-check` only: the full SHA of the revision the request named, when there is no
    /// request file.
    #[arg(long, value_name = "SHA")]
    revision: Option<String>,
    /// `kb-check` only: which request the answer is for (default internal).
    #[arg(long = "use", value_enum, value_name = "AUDIENCE")]
    audience: Option<Use>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    User,
    Project,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Scope {
    /// `map` and `trace`: the working tree, or `--head` when given.
    Default,
    Base(OsString),
    Staged,
    Worktree,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Inspect {
    pub mode: Mode,
    pub scope: Scope,
    pub head: Option<OsString>,
    /// Validated, deduplicated ticket URLs; `None` when `--ticket` was not given.
    pub tickets: Option<Vec<String>>,
    /// `--focus`: listed first; empty when not given.
    pub focus: String,
    pub limit: usize,
    /// `--plan`, `Basic` when not given.
    pub plan: Plan,
    /// The `trace` name, if any, then every `--term`, as typed.
    pub terms: Vec<String>,
    /// `--profile`: the one profile to read; `None` means find profiles by remote.
    pub profile: Option<PathBuf>,
    /// `--kb-request`: print the knowledge base request instead of the report.
    pub kb_request: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Install(Target),
    /// Mirror `<checkout>/references/projects/secrets` into both user installs.
    SyncProfiles(Option<PathBuf>),
    /// List the profiles of `<DIR>/references/projects` (default: where `review` looks) with
    /// their header values, as JSON.
    ListProfiles(Option<PathBuf>),
    /// Render Mermaid from a file or standard input.
    Diagram {
        path: Option<String>,
        ascii: bool,
    },
    /// Check a PR summary or code review draft from a file or standard input.
    CheckDraft {
        path: Option<String>,
        kind: DraftKind,
        /// The reviewed commit: a full SHA in lower case.
        head: String,
        /// `--base`: where to look up names the head does not have; a full SHA in lower case.
        base: Option<String>,
        /// `--kb`: the saved output of `repo-context-review-kb`; standard input when `-`.
        kb: Option<PathBuf>,
    },
    /// Check the findings export of a review: the file is required, never standard input.
    CheckFindings {
        path: PathBuf,
        /// `--kb`, once per saved output of `repo-context-review-kb`.
        kb: Vec<PathBuf>,
    },
    Inspect(Inspect),
    KbCheck(KbCheck),
}

/// `kb-check`: the answer of the knowledge base, and the request it is for.
#[derive(Debug, PartialEq, Eq)]
pub struct KbCheck {
    /// The file with the answer; standard input when `None` or `-`.
    pub path: Option<String>,
    pub status: Option<u16>,
    pub transport_error: Option<u8>,
    /// The request body file, or else the revision it named.
    pub request: Option<PathBuf>,
    pub revision: Option<String>,
    pub audience: Use,
}

/// What to print and how to exit instead of running a command.
#[derive(Debug, PartialEq, Eq)]
pub struct Exit {
    pub code: u8,
    /// `true` for stdout (help, version), `false` for stderr.
    pub stdout: bool,
    pub text: String,
}

impl Exit {
    /// A usage error: exit 2, usage line, then `repo-context-review: error: MESSAGE`.
    fn usage(message: &str) -> Exit {
        let usage = Cli::command().render_usage().to_string();
        Exit {
            code: 2,
            stdout: false,
            text: format!("{usage}\n{PROGRAM}: error: {message}\n"),
        }
    }
}

pub fn parse<I, T>(args: I) -> Result<Command, Exit>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match Cli::try_parse_from(args) {
        Ok(cli) => cli.validate().map_err(|message| Exit::usage(&message)),
        Err(err) if !err.use_stderr() => Err(Exit {
            code: 0,
            stdout: true,
            text: err.to_string(),
        }),
        Err(err) => {
            let rendered = err.to_string();
            let first = rendered.lines().next().unwrap_or("");
            Err(Exit::usage(first.strip_prefix("error: ").unwrap_or(first)))
        }
    }
}

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|v| !v.is_empty())
}

impl Cli {
    /// Cross-validation that clap cannot express. The error is a usage message.
    fn validate(mut self) -> Result<Command, String> {
        let (raw_base, raw_head) = (self.base.take(), self.head.take());
        let base = non_empty(raw_base.clone());
        let head = non_empty(raw_head.clone());
        let profile = non_empty(self.profile.take()).map(PathBuf::from);
        let name = self.name.take().filter(|n| !n.is_empty());
        self.check_flag_scopes()?;
        // Every inspection argument except `--base`, `--head` and `--limit`.
        let scans = self.staged
            || self.worktree
            || !self.term.is_empty()
            || !self.focus.is_empty()
            || !self.ticket.is_empty()
            || self.plan.is_some()
            || self.kb_request
            || profile.is_some();
        if self.mode == Mode::KbCheck {
            let others = scans
                || self.ascii
                || self.limit.is_some()
                || self.kind.is_some()
                || raw_head.is_some()
                || raw_base.is_some();
            return self.kb_check(others, name);
        }
        if self.mode == Mode::CheckDraft {
            let others = scans || self.ascii || self.limit.is_some();
            // An explicit empty `--head` or `--base` is an invalid SHA here, not an omitted flag.
            let kb = std::mem::take(&mut self.kb);
            return check_draft(others, self.kind, [raw_head, raw_base], kb, name);
        }
        if self.mode == Mode::CheckFindings {
            let others = scans || self.ascii || self.limit.is_some();
            let kb = std::mem::take(&mut self.kb);
            return check_findings(others || raw_head.is_some() || raw_base.is_some(), kb, name);
        }
        let inspects = scans || base.is_some();
        if matches!(
            self.mode,
            Mode::Install | Mode::SyncProfiles | Mode::ListProfiles | Mode::Diagram
        ) {
            return maintenance_command(self.mode, inspects || head.is_some(), name, self.ascii);
        }
        self.inspect_command(base, head, profile, name)
    }

    /// Flags that belong to one command are refused with any other.
    fn check_flag_scopes(&self) -> Result<(), String> {
        if self.has_kb_check_flags() && self.mode != Mode::KbCheck {
            return Err(
                "--status, --transport-error, --request, --revision and --use apply only to kb-check."
                    .to_owned(),
            );
        }
        if self.ascii && self.mode != Mode::Diagram {
            return Err("--ascii applies only to diagram.".to_owned());
        }
        if self.kind.is_some() && self.mode != Mode::CheckDraft {
            return Err("--kind applies only to check-draft.".to_owned());
        }
        if !self.kb.is_empty() && !matches!(self.mode, Mode::CheckDraft | Mode::CheckFindings) {
            return Err("--kb applies only to check-draft and check-findings.".to_owned());
        }
        Ok(())
    }

    fn has_kb_check_flags(&self) -> bool {
        self.status.is_some()
            || self.transport_error.is_some()
            || self.request.is_some()
            || self.revision.is_some()
            || self.audience.is_some()
    }

    /// `kb-check` takes the answer's status or transport error, the request it is for and a
    /// file; nothing else.
    fn kb_check(self, others: bool, name: Option<String>) -> Result<Command, String> {
        if others {
            return Err("kb-check takes only --status, --transport-error, --request, --revision, --use and a file.".to_owned());
        }
        match (&self.status, &self.transport_error) {
            (None, None) => return Err("kb-check needs --status or --transport-error.".to_owned()),
            (Some(_), Some(_)) => {
                return Err("kb-check takes --status or --transport-error, not both.".to_owned());
            }
            _ => {}
        }
        let request = self.request.filter(|r| !r.is_empty()).map(PathBuf::from);
        match (&request, &self.revision) {
            (Some(_), Some(_)) => {
                return Err("kb-check takes --request or --revision, not both.".to_owned());
            }
            (None, None) => {
                return Err("kb-check needs --request FILE or --revision SHA.".to_owned());
            }
            (None, Some(revision)) if !draft::is_full_sha(revision) => {
                return Err(
                    "kb-check --revision needs the full SHA of a commit, in lower case.".to_owned(),
                );
            }
            _ => {}
        }
        Ok(Command::KbCheck(KbCheck {
            path: name,
            status: self.status,
            transport_error: self.transport_error,
            request,
            revision: self.revision,
            audience: self.audience.unwrap_or_default(),
        }))
    }

    /// `map`, `trace` and `review`. `base`, `head`, `profile` and `name` were taken out of
    /// `self` and emptied values dropped.
    fn inspect_command(
        self,
        base: Option<OsString>,
        head: Option<OsString>,
        profile: Option<PathBuf>,
        name: Option<String>,
    ) -> Result<Command, String> {
        let review = self.mode == Mode::Review;
        if (self.mode == Mode::Trace) != name.is_some() {
            return Err("trace needs a name. map and review take no name.".to_owned());
        }
        if (self.staged || self.worktree) && head.is_some() {
            return Err("Do not mix a mutable snapshot and --head.".to_owned());
        }
        if review != (base.is_some() || self.staged || self.worktree) {
            return Err(
                "review requires exactly one of --base REF, --staged, --worktree.".to_owned(),
            );
        }
        if !self.ticket.is_empty() && !review {
            return Err("--ticket applies only to review.".to_owned());
        }
        if profile.is_some() && !review {
            return Err("--profile applies only to review.".to_owned());
        }
        // Only words the user typed are limited here; inferred words are handled when searching.
        let too_long = name
            .iter()
            .chain(self.term.iter())
            .any(|word| word.chars().count() > TERM_LENGTH);
        if too_long {
            return Err(format!(
                "Search terms must be {TERM_LENGTH} characters or fewer."
            ));
        }
        let tickets = if self.ticket.is_empty() {
            None
        } else {
            Some(tickets::validate(&self.ticket)?)
        };
        let scope = match base {
            Some(base) => Scope::Base(base),
            None if self.staged => Scope::Staged,
            None if self.worktree => Scope::Worktree,
            None => Scope::Default,
        };
        Ok(Command::Inspect(Inspect {
            mode: self.mode,
            scope,
            head,
            tickets,
            focus: self.focus,
            limit: usize::from(self.limit.unwrap_or(24)),
            plan: self.plan.unwrap_or_default(),
            terms: name.into_iter().chain(self.term).collect(),
            profile,
            kb_request: self.kb_request,
        }))
    }
}

/// `install`, `sync-profiles`, `list-profiles` and `diagram`, which take no inspection
/// arguments.
fn maintenance_command(
    mode: Mode,
    inspects: bool,
    name: Option<String>,
    ascii: bool,
) -> Result<Command, String> {
    if inspects {
        let command = match mode {
            Mode::Install => "install",
            Mode::Diagram => "diagram",
            Mode::ListProfiles => "list-profiles",
            _ => "sync-profiles",
        };
        return Err(format!(
            "Do not combine {command} with inspection arguments."
        ));
    }
    match mode {
        Mode::Diagram => Ok(Command::Diagram { path: name, ascii }),
        Mode::SyncProfiles => Ok(Command::SyncProfiles(name.map(PathBuf::from))),
        Mode::ListProfiles => Ok(Command::ListProfiles(name.map(PathBuf::from))),
        _ => match name.as_deref() {
            Some("user") => Ok(Command::Install(Target::User)),
            Some("project") => Ok(Command::Install(Target::Project)),
            _ => Err("install user | install project".to_owned()),
        },
    }
}

/// `check-draft` takes `--kind`, a full `--head` SHA, an optional full `--base` SHA, an
/// optional `--kb` file and a file; nothing else.
fn check_draft(
    others: bool,
    kind: Option<DraftKind>,
    [head, base]: [Option<OsString>; 2],
    kb: Vec<OsString>,
    name: Option<String>,
) -> Result<Command, String> {
    if others {
        return Err("check-draft takes only --kind, --head, --base, --kb and a file.".to_owned());
    }
    let Some(kind) = kind else {
        return Err("check-draft needs --kind summary or --kind review.".to_owned());
    };
    let head = full_sha(head)
        .ok_or("check-draft needs --head with the full SHA of the reviewed commit.")?;
    let base = base
        .map(|b| full_sha(Some(b)).ok_or("check-draft --base needs the full SHA of a commit."))
        .transpose()?;
    if kb.len() > 1 {
        return Err("check-draft takes one --kb file.".to_owned());
    }
    let kb = kb.into_iter().next().map(PathBuf::from);
    if kb.as_ref().is_some_and(|k| k.as_os_str().is_empty()) {
        return Err("check-draft --kb needs a file.".to_owned());
    }
    // `-` (or no FILE) reads the draft from standard input, which can hold only one of the two.
    let stdin_draft = matches!(name.as_deref(), None | Some("-"));
    if stdin_draft && kb.as_ref().is_some_and(|k| k.as_os_str() == "-") {
        return Err(
            "check-draft reads --kb from standard input only when the draft is a file.".to_owned(),
        );
    }
    Ok(Command::CheckDraft {
        path: name,
        kind,
        head,
        base,
        kb,
    })
}

/// `check-findings` takes a `--kb` file per saved output and a file; standard input is not read.
fn check_findings(
    others: bool,
    kb: Vec<OsString>,
    name: Option<String>,
) -> Result<Command, String> {
    if others {
        return Err("check-findings takes only --kb and a file.".to_owned());
    }
    let kb: Vec<PathBuf> = kb.into_iter().map(PathBuf::from).collect();
    if kb.iter().any(|k| k.as_os_str().is_empty()) {
        return Err("check-findings --kb needs a file.".to_owned());
    }
    if kb.iter().any(|k| k.as_os_str() == "-") {
        return Err(
            "check-findings --kb needs a file; it does not read standard input.".to_owned(),
        );
    }
    match name {
        Some(name) if name != "-" => Ok(Command::CheckFindings {
            path: PathBuf::from(name),
            kb,
        }),
        _ => Err("check-findings needs a file; it does not read standard input.".to_owned()),
    }
}

/// The value in lower case when it is a full commit SHA.
fn full_sha(value: Option<OsString>) -> Option<String> {
    value
        .and_then(|v| v.into_string().ok())
        .map(|v| v.to_ascii_lowercase())
        .filter(|v| draft::is_full_sha(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, Exit> {
        parse(std::iter::once(PROGRAM).chain(args.iter().copied()))
    }

    fn inspect(args: &[&str]) -> Inspect {
        match parse_args(args) {
            Ok(Command::Inspect(inspect)) => inspect,
            other => panic!("{args:?}: {other:?}"),
        }
    }

    fn usage_message(args: &[&str]) -> String {
        match parse_args(args) {
            Err(Exit {
                code: 2,
                stdout: false,
                text,
            }) => text,
            other => panic!("{args:?}: {other:?}"),
        }
    }

    #[test]
    fn map_defaults() {
        let got = inspect(&["map"]);
        assert_eq!(got.mode, Mode::Map);
        assert_eq!(got.scope, Scope::Default);
        assert_eq!((got.head, got.tickets, got.limit), (None, None, 24));
        assert_eq!(got.plan, Plan::Basic);
    }

    #[test]
    fn plans() {
        assert_eq!(inspect(&["map", "--plan", "basic"]).plan, Plan::Basic);
        assert_eq!(
            inspect(&["trace", "x", "--plan", "advanced"]).plan,
            Plan::Advanced
        );
        assert_eq!(
            inspect(&["review", "--staged", "--plan", "advanced"]).plan,
            Plan::Advanced
        );
        assert!(usage_message(&["map", "--plan", "pro"]).contains("--plan"));
        assert!(
            usage_message(&["install", "user", "--plan", "basic"])
                .contains("Do not combine install with inspection arguments.")
        );
        assert!(
            usage_message(&["sync-profiles", "--plan", "advanced"])
                .contains("Do not combine sync-profiles with inspection arguments.")
        );
    }

    #[test]
    fn the_trace_name_comes_before_the_terms_and_everything_is_kept_as_typed() {
        assert_eq!(
            inspect(&["trace", "name", "--term", "b", "--term", "a", "--term", "b"]).terms,
            ["name", "b", "a", "b"]
        );
        assert_eq!(inspect(&["review", "--staged", "--term", "x"]).terms, ["x"]);
        assert_eq!(inspect(&["map", "--term", ""]).terms, [""]);
        assert!(inspect(&["map"]).terms.is_empty());
    }

    #[test]
    fn review_scopes() {
        assert_eq!(inspect(&["review", "--staged"]).scope, Scope::Staged);
        assert_eq!(inspect(&["review", "--worktree"]).scope, Scope::Worktree);
        assert_eq!(
            inspect(&["review", "--base", "main", "--head", "f"]).scope,
            Scope::Base("main".into())
        );
        assert_eq!(
            inspect(&["review", "--base", "main", "--head", "f"]).head,
            Some("f".into())
        );
    }

    #[test]
    fn empty_head_means_head_and_empty_name_means_none() {
        assert_eq!(inspect(&["map", "--head", ""]).head, None);
        assert!(usage_message(&["trace", ""]).contains("trace needs a name"));
    }

    #[test]
    fn profile_applies_only_to_review() {
        assert_eq!(
            inspect(&["review", "--staged", "--profile", "p.md"]).profile,
            Some(PathBuf::from("p.md"))
        );
        assert_eq!(inspect(&["review", "--staged"]).profile, None);
        assert_eq!(
            inspect(&["review", "--staged", "--profile", ""]).profile,
            None
        );
        assert!(
            usage_message(&["map", "--profile", "p.md"])
                .contains("--profile applies only to review.")
        );
        assert!(
            usage_message(&["install", "user", "--profile", "p.md"])
                .contains("Do not combine install with inspection arguments.")
        );
    }

    #[test]
    fn list_profiles_takes_an_optional_folder_and_nothing_else() {
        assert_eq!(
            parse_args(&["list-profiles"]),
            Ok(Command::ListProfiles(None))
        );
        assert_eq!(
            parse_args(&["list-profiles", "checkout"]),
            Ok(Command::ListProfiles(Some(PathBuf::from("checkout"))))
        );
        for args in [
            &["list-profiles", "--head", "HEAD"][..],
            &["list-profiles", "--plan", "basic"],
            &["list-profiles", "--staged"],
        ] {
            assert!(
                usage_message(args)
                    .contains("Do not combine list-profiles with inspection arguments."),
                "{args:?}"
            );
        }
        assert!(usage_message(&["list-profiles", "--ascii"]).contains("--ascii applies only"));
    }

    #[test]
    fn install_targets() {
        assert_eq!(
            parse_args(&["install", "user"]),
            Ok(Command::Install(Target::User))
        );
        assert_eq!(
            parse_args(&["install", "project"]),
            Ok(Command::Install(Target::Project))
        );
    }

    #[test]
    fn tickets_are_validated_and_deduplicated() {
        let got = inspect(&[
            "review",
            "--base",
            "HEAD",
            "--ticket",
            "https://h/1",
            "--ticket",
            "https://h/1",
        ]);
        assert_eq!(got.tickets, Some(vec!["https://h/1".to_owned()]));
        assert!(
            usage_message(&["review", "--base", "HEAD", "--ticket", "ftp://h"])
                .contains("Invalid --ticket #1: only http and https URLs are allowed.")
        );
    }

    #[test]
    fn usage_errors_print_usage_then_the_message() {
        let text = usage_message(&["review"]);
        let mut lines = text.lines().filter(|l| !l.is_empty());
        assert!(
            lines.next().is_some_and(|l| l.starts_with("Usage:")),
            "{text}"
        );
        assert_eq!(
            text.lines().last(),
            Some(
                "repo-context-review: error: review requires exactly one of --base REF, --staged, --worktree."
            )
        );
    }

    #[test]
    fn clap_errors_become_usage_errors() {
        for args in [
            &["--bogus"][..],
            &["map", "--limit", "0"],
            &["map", "--limit", "201"],
            &["map", "--limit", "x"],
            &["review", "--wor"],
            &["review", "--staged", "--worktree"],
            &["nonsense"],
            &[],
        ] {
            let text = usage_message(args);
            assert!(
                text.contains("repo-context-review: error: "),
                "{args:?}: {text}"
            );
            assert!(!text.contains("For more information"), "{args:?}: {text}");
        }
    }

    #[test]
    fn help_and_version_exit_zero_on_stdout() {
        match parse_args(&["--version"]) {
            Err(Exit {
                code: 0,
                stdout: true,
                text,
            }) => assert_eq!(
                text.trim_end(),
                concat!("repo-context-review ", env!("CARGO_PKG_VERSION"))
            ),
            other => panic!("{other:?}"),
        }
        match parse_args(&["--help"]) {
            Err(Exit {
                code: 0,
                stdout: true,
                text,
            }) => assert!(text.contains("Usage:"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_last_repeat_of_a_single_value_option_wins() {
        assert_eq!(
            inspect(&["map", "--head", "a", "--head", "b"]).head,
            Some("b".into())
        );
        assert_eq!(inspect(&["map", "--limit", "5", "--limit", "7"]).limit, 7);
    }

    #[test]
    fn length_limit_is_in_characters() {
        let ok = "測".repeat(TERM_LENGTH);
        assert!(parse_args(&["trace", &ok]).is_ok());
        let long = "測".repeat(TERM_LENGTH + 1);
        assert!(
            usage_message(&["trace", &long])
                .contains("Search terms must be 200 characters or fewer.")
        );
        assert!(usage_message(&["map", "--term", &long]).contains("Search terms must be 200"));
    }

    #[test]
    fn validation_order_matches_python() {
        // name check, then snapshot mix, then scope, then ticket placement, then lengths, then tickets.
        assert!(
            usage_message(&["map", "x", "--staged", "--head", "a"]).contains("trace needs a name")
        );
        assert!(usage_message(&["review", "--staged", "--head", "a"]).contains("Do not mix"));
        assert!(
            usage_message(&["map", "--ticket", "ftp://x"])
                .contains("--ticket applies only to review.")
        );
        let long = "a".repeat(201);
        assert!(
            usage_message(&["review", "--staged", "--term", &long, "--ticket", "ftp://x"])
                .contains("Search terms")
        );
    }

    #[test]
    fn kb_request_applies_to_map_trace_and_review_only() {
        assert!(!inspect(&["map"]).kb_request);
        assert!(inspect(&["map", "--kb-request"]).kb_request);
        assert!(inspect(&["trace", "x", "--kb-request"]).kb_request);
        assert!(inspect(&["review", "--base", "main", "--kb-request"]).kb_request);
        assert!(inspect(&["review", "--staged", "--kb-request"]).kb_request);
        assert!(
            usage_message(&["install", "user", "--kb-request"])
                .contains("Do not combine install with inspection arguments.")
        );
        assert!(
            usage_message(&["diagram", "--kb-request"])
                .contains("Do not combine diagram with inspection arguments.")
        );
        assert!(
            usage_message(&["check-draft", "--kind", "summary", "--kb-request"])
                .contains("check-draft takes only")
        );
    }

    fn kb_check(args: &[&str]) -> KbCheck {
        match parse_args(args) {
            Ok(Command::KbCheck(check)) => check,
            other => panic!("{args:?}: {other:?}"),
        }
    }

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn kb_check_takes_a_status_or_a_transport_error_and_a_request_or_a_revision() {
        let got = kb_check(&[
            "kb-check",
            "--status",
            "200",
            "--revision",
            SHA,
            "answer.json",
        ]);
        assert_eq!(got.status, Some(200));
        assert_eq!(got.path.as_deref(), Some("answer.json"));
        assert_eq!(got.audience, Use::Internal);
        let got = kb_check(&[
            "kb-check",
            "--transport-error",
            "7",
            "--request",
            "r.json",
            "--use",
            "outward",
        ]);
        assert_eq!(got.transport_error, Some(7));
        assert_eq!(got.request, Some(PathBuf::from("r.json")));
        assert_eq!(got.audience, Use::Outward);
    }

    #[test]
    fn kb_check_refuses_what_it_cannot_check_or_does_not_take() {
        for args in [
            &["kb-check", "--revision", SHA][..],
            &["kb-check", "--status", "200"],
            &["kb-check", "--status", "200", "--revision", "main"],
            &[
                "kb-check",
                "--status",
                "200",
                "--revision",
                SHA,
                "--request",
                "r",
            ],
            &["kb-check", "--status", "99", "--revision", SHA],
            &["kb-check", "--transport-error", "0", "--revision", SHA],
            &[
                "kb-check",
                "--status",
                "200",
                "--revision",
                SHA,
                "--base",
                "x",
            ],
            &["map", "--status", "200"],
            &["map", "--use", "outward"],
        ] {
            assert!(usage_message(args).contains("error:"), "{args:?}");
        }
    }

    const DRAFT_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn check_draft_kb(args: &[&str]) -> Option<PathBuf> {
        match parse_args(args) {
            Ok(Command::CheckDraft { kb, .. }) => kb,
            other => panic!("{args:?}: {other:?}"),
        }
    }

    #[test]
    fn check_draft_takes_kb() {
        let base = ["check-draft", "--kind", "summary", "--head", DRAFT_SHA];
        assert_eq!(check_draft_kb(&[&base[..], &["d.md"]].concat()), None);
        assert_eq!(
            check_draft_kb(&[&base[..], &["--kb", "kb.json", "d.md"]].concat()),
            Some(PathBuf::from("kb.json"))
        );
        // The knowledge base output may come from standard input only when the draft is a file.
        assert_eq!(
            check_draft_kb(&[&base[..], &["--kb", "-", "d.md"]].concat()),
            Some(PathBuf::from("-"))
        );
        assert_eq!(
            check_draft_kb(&[&base[..], &["--kb", "kb.json"]].concat()),
            Some(PathBuf::from("kb.json"))
        );
    }

    #[test]
    fn kb_applies_only_to_check_draft() {
        for args in [
            &["map", "--kb", "kb.json"][..],
            &["review", "--base", "main", "--kb", "kb.json"],
            &["diagram", "--kb", "kb.json"],
            &[
                "kb-check",
                "--status",
                "200",
                "--revision",
                SHA,
                "--kb",
                "k",
            ],
        ] {
            assert!(
                usage_message(args)
                    .contains("--kb applies only to check-draft and check-findings."),
                "{args:?}"
            );
        }
    }

    #[test]
    fn check_draft_refuses_an_empty_kb_or_two_inputs_on_standard_input() {
        let base = ["check-draft", "--kind", "summary", "--head", DRAFT_SHA];
        assert!(
            usage_message(&[&base[..], &["--kb", "", "d.md"]].concat())
                .contains("check-draft --kb needs a file.")
        );
        for rest in [&["--kb", "-"][..], &["--kb", "-", "-"]] {
            assert!(
                usage_message(&[&base[..], rest].concat()).contains(
                    "check-draft reads --kb from standard input only when the draft is a file."
                ),
                "{rest:?}"
            );
        }
        assert!(
            usage_message(&[&base[..], &["--staged"]].concat())
                .contains("check-draft takes only --kind, --head, --base, --kb and a file.")
        );
    }
}
