use std::path::PathBuf;

mod inspect;
mod lint;
pub(crate) use inspect::*;
pub(crate) use lint::*;

use crate::serve::ServeArgs;
use crate::update::UpdateArgs;
use clap::{Args, Parser, Subcommand, ValueEnum};

/// The top-level command model used by parsing, help, and completion.
#[derive(Debug, Parser)]
#[command(
    name = "wright",
    disable_version_flag = true,
    disable_help_subcommand = true,
    subcommand_precedence_over_arg = true,
    about = "Wright compiler and Workshop tooling CLI",
    long_about = LONG_ABOUT
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
    /// Print the implementation and driver versions.
    #[arg(long, action = clap::ArgAction::SetTrue)]
    pub(crate) version: bool,
}

pub(crate) fn is_query_command(command: &str) -> bool {
    const QUERIES: &str = "inspect rules symbols refs cfg callgraph cost lookup package-search package-list package-outdated";
    QUERIES.split(' ').any(|query| query == command)
}

pub(crate) const LONG_ABOUT: &str = "Wright compiler and Workshop tooling CLI.

Commands check correctness, summarize semantic hotspots, lint, compile,
resolve owner names and signatures (`lookup`), or reconstruct source
through the typed wright-driver result envelope.
`inspect`
prints the semantic summary, and its query subcommands (symbols, refs, cfg,
callgraph, cost) expose each detail area. `compile` writes the program to
`<input stem>.ow` and reports only status and problems; `-o -` prints the
program to stdout. `convert` keeps its source artifact stdout contract; JSON
mode prints only one wright-result/v1 envelope to stdout. `serve` exposes the versioned
wright-agent/v1 session contract over stdio, JSON-RPC 2.0, or MCP.
`agent install` writes the canonical Wright agent guide into a project's
agent skills directory.

EXIT CODES:
    0  success
    1  source/user error
    2  usage error
    3  recognized but unsupported input or operation
    4  internal/environment failure

WORKFLOW OPTIONS:
    --kind <KIND>        Input frontend: auto|opy|ostw|workshop|protocol
    --target <TARGET>    Reconstruction target for convert: opy|ostw
    --locale <LOCALE>    Workshop client locale override
    --to <LOCALE>        Workshop output locale (compile only)
    --root <DIR>         Include/project root for source inputs
    --opy-provider <PATH> Explicit local first-party OPY provider executable
    --profile <PROFILE>  WIR transformation policy: off|compat (Workshop input only)
    -o, --output <PATH>  Write the program to PATH, or `-` for stdout (compile only)
    --force              Replace an existing compile output file without asking
    --copy               Also copy the compiled program to the clipboard
    -f, --format <FMT>   Output format: text|json
    --renderer <MODE>    Presentation: auto|terminal|plain|github-actions
    --color <POLICY>     ANSI color: auto|always|never
    --fail-on <LEVEL>    Fail (exit 1) when a diagnostic or finding reaches LEVEL: error|warning|info
    --trace[=<FORMAT>]   Write the execution trace to stderr: text|json (compile, check)

LINT OPTIONS:
    --lint-config <PATH>       Read project lint configuration YAML
    --rule-file <PATH>         Load a local YAML rule file or directory (repeatable)
    --disable-rule <ID>         Disable a lint rule (repeatable)
    --rule-severity <ID>:<SEV>  Override a lint rule severity (repeatable)

FINDING SELECTION (check, analyze, lint, inspect cost):
    --severity <LEVEL>  Report findings at or above a severity: error|warning|info
    --rule-id <ID>      Report findings from one lint rule id only
    --file <PATH>       Report findings in one source file (any spelling that resolves to it)
    --max <N>           Report at most N findings (withheld counts are shown)

UPDATE OPTIONS:
    --check              Resolve update targets and report availability without modifying anything
    --version <VERSION>  Install an exact version (`update self`, `update provider <NAME>`)";

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Parse, lower, validate, lint, and emit Workshop text.
    Compile(CompileArgs),
    /// Reconstruct validated Workshop input as canonical OPY source; OSTW is
    /// recognized but unavailable because DEL/OSTW provider support is not
    /// currently shipped.
    Convert(ConvertArgs),
    /// Check frontend, project, semantic, validation, and lint diagnostics.
    Check(ReportArgs),
    /// Summarize Workshop cost, complexity hotspots, risk indicators, and
    /// cross-cutting state.
    Analyze(AnalyzeArgs),
    /// Parse, lower, and report lint findings. The `package` subcommand
    /// manages GitHub lint rule packages (#844).
    #[command(
        args_conflicts_with_subcommands = true,
        subcommand_precedence_over_arg = true
    )]
    Lint(LintArgs),
    /// Parse, lower, and inspect semantic facts: the bare command prints the
    /// summary, and its query subcommands expose each detail area (#429).
    #[command(
        args_conflicts_with_subcommands = true,
        subcommand_precedence_over_arg = true
    )]
    Inspect(InspectArgs),
    /// Resolve a display name, near spelling, or guess to the language
    /// owner's accepted spelling and signature (#529). Use it before writing
    /// in an unfamiliar language and when a name is rejected.
    Lookup(LookupArgs),
    /// Generate static shell completion from the command model.
    Completion(CompletionArgs),
    /// Update Wright-managed components: a standalone installation and
    /// installed first-party providers.
    Update(UpdateArgs),
    /// Install the canonical Wright agent guide into a project so coding
    /// agents discover and prefer Wright's semantic surfaces (#415).
    Agent(AgentArgs),
    /// Serve the versioned agent contract over stdio, JSON-RPC 2.0, or MCP.
    Serve(ServeArgs),
    /// Compare two Workshop texts using canonical WIR semantics (internal gate command).
    #[command(name = "semantic-compare", hide = true)]
    SemanticCompare(SemanticCompareArgs),
}

#[derive(Debug, Args)]
pub(crate) struct CompileArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) policy: crate::serve::LintPolicyArgs,
    #[command(flatten)]
    pub(crate) trace: TraceArgs,
    /// Write the program to PATH instead of `<input stem>.ow`; `-` prints the
    /// program to stdout and nothing else.
    #[arg(short = 'o', long, value_name = "PATH")]
    pub(crate) output: Option<PathBuf>,
    /// Workshop output locale; defaults to the input's locale. Use it to
    /// convert Workshop text between client locales independently of
    /// `--locale`, which stays the input locale override.
    #[arg(long, value_name = "LOCALE")]
    pub(crate) to: Option<String>,
    /// Replace an existing output file without asking (never the input).
    #[arg(long)]
    pub(crate) force: bool,
    /// Also copy the program to the system clipboard.
    #[arg(long)]
    pub(crate) copy: bool,
    /// Neither read nor write the `.wright/` run cache (ADR-0027).
    #[arg(long)]
    pub(crate) no_cache: bool,
    /// Compare this run's element cost against the named baseline.
    #[arg(long, value_name = "NAME")]
    pub(crate) baseline: Option<String>,
    /// Record this run's element cost under the named baseline.
    #[arg(long, value_name = "NAME")]
    pub(crate) save_baseline: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct ConvertArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    /// Reconstruction target.
    #[arg(long, value_name = "TARGET")]
    pub(crate) target: ConvertTargetArg,
}

#[derive(Debug, Args)]
pub(crate) struct SemanticCompareArgs {
    /// Expected Workshop text path.
    pub(crate) expected: PathBuf,
    /// Actual Workshop text path, or `-` to read stdin.
    pub(crate) actual: PathBuf,
}

/// Arguments of commands that report findings: shared workflow options plus
/// the finding-selection options (#430).
#[derive(Debug, Args)]
pub(crate) struct ReportArgs {
    /// Return every selected item instead of the default bounded report.
    #[arg(long)]
    pub(crate) all: bool,
    /// Compare this run against the named stored baseline.
    #[arg(long, value_name = "NAME")]
    pub(crate) baseline: Option<String>,
    /// Record this run's complete result under the named baseline.
    #[arg(long, value_name = "NAME")]
    pub(crate) save_baseline: Option<String>,
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) select: SelectArgs,
    #[command(flatten)]
    pub(crate) policy: crate::serve::LintPolicyArgs,
    #[command(flatten)]
    pub(crate) trace: TraceArgs,
}

/// The execution trace option (#1079). The trace goes to stderr and never
/// changes stdout or the exit code.
#[derive(Debug, Args, Clone, Copy, Default)]
pub(crate) struct TraceArgs {
    /// Write the execution trace to stderr: `text` (indented span tree) or
    /// `json` (one object per line). Bare `--trace` means `text`.
    #[arg(
        long,
        value_enum,
        value_name = "FORMAT",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "text"
    )]
    pub(crate) trace: Option<OutputFormatArg>,
}

/// Arguments of `analyze`: shared workflow options, finding selection, and
/// an explicit expansion option.
#[derive(Debug, Args)]
pub(crate) struct AnalyzeArgs {
    #[command(flatten)]
    pub(crate) common: CommonArgs,
    #[command(flatten)]
    pub(crate) select: SelectArgs,
    /// Return every item in the report.
    #[arg(long)]
    pub(crate) all: bool,
}

/// Finding-selection options shared by `check`, `analyze`, `lint`, and
/// `inspect cost` (#429). Selection narrows reported output only — verdicts
/// and exit codes always reflect the complete set.
#[derive(Debug, Args, Default)]
pub(crate) struct SelectArgs {
    /// Report findings at or above this severity only.
    #[arg(long, value_enum, value_name = "LEVEL")]
    pub(crate) severity: Option<SeverityArg>,
    /// Report findings produced by this lint rule id only; an unknown id is
    /// a usage error.
    #[arg(long, value_name = "ID")]
    pub(crate) rule_id: Option<String>,
    /// Report findings located in this source file only; any spelling that
    /// resolves to the same file (as passed, root-relative, or absolute)
    /// selects it.
    #[arg(long, value_name = "PATH")]
    pub(crate) file: Option<String>,
    /// Report at most N findings; withheld findings are reported, never
    /// silently dropped.
    #[arg(long, value_name = "N")]
    pub(crate) max: Option<usize>,
}

#[derive(Debug, Args)]
pub(crate) struct CommonArgs {
    /// Input path; `-` reads standard input and an omitted path uses the current directory.
    #[arg(value_name = "INPUT")]
    pub(crate) input: Option<PathBuf>,
    /// Input frontend.
    #[arg(long, value_enum, default_value_t = SourceKindArg::Auto)]
    pub(crate) kind: SourceKindArg,
    /// Workshop client locale override.
    #[arg(long, value_name = "LOCALE")]
    pub(crate) locale: Option<String>,
    /// Include/project root for source inputs.
    #[arg(long, value_name = "DIR")]
    pub(crate) root: Option<PathBuf>,
    /// Override the first-party OPY provider executable.
    #[arg(long, value_name = "PATH")]
    pub(crate) opy_provider: Option<PathBuf>,
    /// WIR transformation policy.
    #[arg(long, value_enum, default_value_t = ProfileArg::Off)]
    pub(crate) profile: ProfileArg,
    /// Output format.
    #[arg(short = 'f', long, value_enum, default_value_t = OutputFormatArg::Text)]
    pub(crate) format: OutputFormatArg,
    /// Renderer environment; `auto` detects terminal, CI, and GitHub Actions.
    #[arg(long, value_enum, default_value_t = RendererArg::Auto)]
    pub(crate) renderer: RendererArg,
    /// ANSI color policy.
    #[arg(long, value_enum, default_value_t = ColorArg::Auto)]
    pub(crate) color: ColorArg,
    /// Fail with exit 1 and a FAIL verdict when the result's highest
    /// diagnostic or finding severity reaches this threshold (ADR-0030
    /// decision 13). Off by default; the gate can only raise a verdict —
    /// it never turns a failing command into a passing one.
    #[arg(long, value_enum, value_name = "LEVEL")]
    pub(crate) fail_on: Option<SeverityArg>,
}

/// Arguments of `lookup` (#529): the free-text query, the language selector,
/// and the optional narrowing fields of the `lookup` operation. It answers
/// from language vocabulary alone, so it takes no input path.
#[derive(Debug, Args)]
pub(crate) struct LookupArgs {
    /// Free text to resolve: a display name, a near spelling, or a guess.
    #[arg(value_name = "QUERY")]
    pub(crate) query: Option<String>,
    /// The language vocabulary to query.
    #[arg(long, value_enum, value_name = "LANG", default_value_t = LookupLanguageArg::Workshop)]
    pub(crate) language: LookupLanguageArg,
    /// Restrict entries to one kind. `--only` is the category filter
    /// spelling (ADR-0035); `--kind` already selects the input frontend on
    /// workflow commands.
    #[arg(long = "only", value_enum, value_name = "KIND")]
    pub(crate) only: Option<LookupKindArg>,
    /// List the members, parameters, or settings children of this identity:
    /// an enum domain, a callable, or a settings path prefix.
    #[arg(long, value_name = "IDENTITY")]
    pub(crate) within: Option<String>,
    /// Workshop display-name locale.
    #[arg(long, value_name = "LOCALE")]
    pub(crate) locale: Option<String>,
    /// Maximum entries; the default is 3 and the maximum is 10.
    #[arg(long, value_name = "N")]
    pub(crate) limit: Option<usize>,
    /// Override the first-party OPY provider executable.
    #[arg(long, value_name = "PATH")]
    pub(crate) opy_provider: Option<PathBuf>,
    /// Load a local YAML rule file or directory (repeatable).
    #[arg(long = "rule-file", value_name = "PATH")]
    pub(crate) rule_file: Vec<PathBuf>,
    /// Output format.
    #[arg(short = 'f', long, value_enum, default_value_t = OutputFormatArg::Text)]
    pub(crate) format: OutputFormatArg,
    /// Renderer environment; `auto` detects terminal, CI, and GitHub Actions.
    #[arg(long, value_enum, default_value_t = RendererArg::Auto)]
    pub(crate) renderer: RendererArg,
    /// ANSI color policy.
    #[arg(long, value_enum, default_value_t = ColorArg::Auto)]
    pub(crate) color: ColorArg,
}

/// The language a `lookup` request queries (`capabilities.languages`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum LookupLanguageArg {
    Workshop,
    Opy,
}

impl LookupLanguageArg {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Workshop => "workshop",
            Self::Opy => "opy",
        }
    }
}

/// Entry kinds the `lookup` operation filters on (ADR-0021): the union of
/// the kinds both owners emit (#563), so a kind a previous response taught
/// the caller is always filterable. A kind one language never emits
/// answers `[]` there.
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum LookupKindArg {
    Action,
    Value,
    Event,
    EnumMember,
    Enum,
    Setting,
    Parameter,
    SettingPath,
    MemberAction,
    MemberValue,
    Structural,
    Operator,
}

impl LookupKindArg {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Value => "value",
            Self::Event => "event",
            Self::EnumMember => "enumMember",
            Self::Enum => "enum",
            Self::Setting => "setting",
            Self::Parameter => "parameter",
            Self::SettingPath => "settingPath",
            Self::MemberAction => "memberAction",
            Self::MemberValue => "memberValue",
            Self::Structural => "structural",
            Self::Operator => "operator",
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct CompletionArgs {
    #[command(subcommand)]
    pub(crate) subcommand: Option<CompletionSubcommand>,

    /// Shell to generate completion for: bash|zsh|fish|powershell.
    #[arg(value_enum, value_name = "SHELL")]
    pub(crate) shell: Option<ShellArg>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum CompletionSubcommand {
    /// Install generated shell completions into standard user-local directories.
    Install(CompletionInstallArgs),
    /// Regenerate the completion files already installed, so they match this
    /// version. `wright update` runs it from the new binary.
    Refresh,
}

#[derive(Debug, Args)]
#[command(after_help = format!("\
Setup:
  wright agent install                              install the agent guide
  wright agent install --hook claude                 also register the Claude Code edit hook
  wright agent install --hook codex                  also register the Codex edit hook
  wright agent install --hook cursor|vscode          also register the editor edit hook
  wright agent install --hook codex -- --locale zh-CN
                                                    store the project's input and locale
                                                    (the form `wright check` takes)
The hook runs only after its harness loads it: Claude Code reads
.claude/settings.local.json; Cursor needs a trusted workspace; VS Code needs
the Copilot session target.
Codex activation:
{}
Verify with `wright agent hook post-edit --help` and the command install prints.",
    crate::agent::CODEX_HOOK_ACTIVATION))]
pub(crate) struct AgentArgs {
    #[command(subcommand)]
    pub(crate) subcommand: Option<AgentSubcommand>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum AgentSubcommand {
    /// Install the canonical Wright agent guide as an agent skill in the
    /// project; re-running refreshes it in place.
    Install(AgentInstallArgs),
    /// Emit the advertised agent operations as client tool definitions for
    /// code-executing agents, or as plain JSON Schema for other harnesses (#535).
    Tools(AgentToolsArgs),
    /// Commands a harness runs as hooks.
    Hook(AgentHookArgs),
}

#[derive(Debug, Args)]
pub(crate) struct AgentHookArgs {
    #[command(subcommand)]
    pub(crate) event: AgentHookEvent,
}

#[derive(Debug, Subcommand)]
pub(crate) enum AgentHookEvent {
    /// Check the program after an edit tool call. Reads the harness's
    /// post-tool-use JSON from stdin. Claude Code: exits 2 with the program's
    /// errors on stderr. Codex, Cursor and VS Code: exit 0 with the errors in
    /// the JSON field the harness reads (`hookSpecificOutput.additionalContext`,
    /// `additional_context`, `additionalContext`) on stdout. All: exit 0 with
    /// no output when there are no errors or the edited file is known not to
    /// be in the program, and exit 1 when Wright itself fails. Cursor and VS
    /// Code payloads name no edited file, so they are checked unfiltered.
    PostEdit(AgentHookCheckArgs),
}

#[derive(Debug, Args)]
pub(crate) struct AgentHookCheckArgs {
    /// The harness that runs the hook, as stored by `wright agent install
    /// --hook`.
    #[arg(long, value_enum, default_value_t = HookTarget::Claude)]
    pub(crate) harness: HookTarget,

    /// After `--`: the check input, then its loading options, as stored by
    /// `wright agent install --hook`.
    #[arg(last = true, value_name = "INPUT [OPTIONS]")]
    pub(crate) check: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ToolsFormat {
    /// Anthropic Messages API client tool definitions for programmatic
    /// (code-execution) tool calling.
    Messages,
    /// One plain JSON Schema per operation for other harnesses.
    JsonSchema,
}

#[derive(Debug, Args)]
pub(crate) struct AgentToolsArgs {
    /// The emitted definition form.
    #[arg(long, value_enum, default_value_t = ToolsFormat::Messages)]
    pub(crate) format: ToolsFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum McpTarget {
    /// Claude Code: `.mcp.json`.
    Claude,
    /// Cursor: `.cursor/mcp.json`.
    Cursor,
    /// VS Code: `.vscode/mcp.json`.
    Vscode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum HookTarget {
    /// Claude Code: `.claude/settings.local.json`.
    Claude,
    /// Codex CLI: `.codex/hooks.json`, loaded for trusted projects only.
    Codex,
    /// Cursor: `.cursor/hooks.json`, loaded for trusted workspaces only.
    Cursor,
    /// VS Code, Copilot session target:
    /// `.github/copilot/settings.local.json`.
    Vscode,
}

#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("harness").args(["mcp", "hook"]).multiple(true))]
pub(crate) struct AgentInstallArgs {
    /// Destination skills directory; the guide installs under DIR/wright
    /// (default: .agents/skills in the current project).
    #[arg(long, value_name = "DIR")]
    pub(crate) dest: Option<PathBuf>,

    /// Replace whatever already occupies the guide path when it was not
    /// installed by `wright agent install`, or a `wright` MCP server entry
    /// that is not the one this command generates, or a Wright hook entry
    /// that differs from the generated one.
    #[arg(long)]
    pub(crate) force: bool,

    /// Report the destination without writing files.
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Also register Wright's MCP server (`wright serve --transport mcp`) in
    /// this harness's project-local config (#509).
    #[arg(long, value_enum, value_name = "TARGET")]
    pub(crate) mcp: Option<McpTarget>,

    /// Also register a hook that checks the program after each edit of the
    /// agent (`Edit`/`Write` in Claude Code, `apply_patch` in Codex, `Write` in
    /// Cursor, the edit tools of the Copilot session target in VS Code), in
    /// this harness's project-local settings (#1098, #1109, #1110).
    #[arg(long, value_enum, value_name = "TARGET")]
    pub(crate) hook: Option<HookTarget>,

    /// Skip the agent guide and only register the MCP server or the hook.
    #[arg(long, requires = "harness")]
    pub(crate) no_guide: bool,

    /// With `--mcp` or `--hook`, after `--`: the server's or check's input,
    /// then its loading options (`--kind`, `--locale`, `--profile`, lint
    /// options), stored in the registered entry. A relative input resolves
    /// against the harness's project directory. Default input: the project
    /// directory.
    #[arg(last = true, requires = "harness", value_name = "INPUT [OPTIONS]")]
    pub(crate) serve: Vec<String>,
}

#[derive(Debug, Args, Clone)]
pub(crate) struct CompletionInstallArgs {
    /// Shell to install completion for (defaults to detecting the current shell).
    #[arg(value_enum, value_name = "SHELL")]
    pub(crate) shell: Option<ShellArg>,

    /// Shell override (alias for positional shell argument).
    #[arg(short = 's', long = "shell", value_enum)]
    pub(crate) shell_flag: Option<ShellArg>,

    /// Explicit destination directory for the completion script.
    #[arg(long, value_name = "DIR")]
    pub(crate) dir: Option<PathBuf>,

    /// Check or print what would be installed without writing files.
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Install/refresh completions for all supported shells.
    #[arg(long)]
    pub(crate) all: bool,

    /// Force overwrite of existing completion files.
    #[arg(long)]
    pub(crate) force: bool,
}

impl CompletionInstallArgs {
    pub(crate) fn effective_shell(&self) -> Option<ShellArg> {
        self.shell.or(self.shell_flag)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum SourceKindArg {
    Auto,
    Opy,
    Ostw,
    #[value(alias = "ws")]
    Workshop,
    #[value(alias = "hir", alias = "json")]
    Protocol,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum OutputFormatArg {
    #[value(alias = "human")]
    Text,
    #[value(alias = "machine")]
    Json,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum ProfileArg {
    Off,
    Compat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum ConvertTargetArg {
    Opy,
    Ostw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum RendererArg {
    Auto,
    Terminal,
    Plain,
    #[value(name = "github-actions", alias = "github")]
    GithubActions,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum ColorArg {
    Auto,
    Always,
    Never,
}

/// Symbol kinds as spelled by the semantic index; `--only` accepts the
/// canonical names plus kebab-case aliases.
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum SymbolKindArg {
    /// `variables.global` symbols.
    #[value(name = "globalVariable", alias = "global-variable")]
    GlobalVariable,
    /// `variables.player` symbols.
    #[value(name = "playerVariable", alias = "player-variable")]
    PlayerVariable,
    /// Subroutines.
    #[value(name = "subroutine")]
    Subroutine,
    /// Rules.
    #[value(name = "rule")]
    Rule,
}

impl SymbolKindArg {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::GlobalVariable => "globalVariable",
            Self::PlayerVariable => "playerVariable",
            Self::Subroutine => "subroutine",
            Self::Rule => "rule",
        }
    }
}

/// Reference kinds as spelled by the semantic index (#531).
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum ReferenceKindArg {
    /// `declaration` references.
    #[value(name = "declaration")]
    Declaration,
    /// `definition` references.
    #[value(name = "definition")]
    Definition,
    /// `read` references.
    #[value(name = "read")]
    Read,
    /// `write` references.
    #[value(name = "write")]
    Write,
    /// `call` references.
    #[value(name = "call")]
    Call,
}

impl ReferenceKindArg {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Declaration => "declaration",
            Self::Definition => "definition",
            Self::Read => "read",
            Self::Write => "write",
            Self::Call => "call",
        }
    }
}

/// Control-flow block kinds as spelled by the `cfg` operation (#531).
#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum CfgBlockKindArg {
    /// The `entry` block.
    #[value(name = "entry")]
    Entry,
    /// The `exit` block.
    #[value(name = "exit")]
    Exit,
    /// `block` basic blocks.
    #[value(name = "block")]
    Block,
    /// `if` branch headers.
    #[value(name = "if")]
    If,
    /// `while` loop headers.
    #[value(name = "while")]
    While,
    /// `for` loop headers.
    #[value(name = "for")]
    For,
}

impl CfgBlockKindArg {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Entry => "entry",
            Self::Exit => "exit",
            Self::Block => "block",
            Self::If => "if",
            Self::While => "while",
            Self::For => "for",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum SeverityArg {
    Error,
    #[value(alias = "warn")]
    Warning,
    Info,
}

impl SeverityArg {
    pub(crate) fn as_severity(self) -> wright_driver::Severity {
        match self {
            Self::Error => wright_driver::Severity::Error,
            Self::Warning => wright_driver::Severity::Warning,
            Self::Info => wright_driver::Severity::Info,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub(crate) enum ShellArg {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell", alias = "pwsh")]
    PowerShell,
}

impl ShellArg {
    pub(crate) const ALL: [Self; 4] = [Self::Bash, Self::Zsh, Self::Fish, Self::PowerShell];

    pub(crate) fn metadata(self) -> (&'static str, &'static str, clap_complete::Shell) {
        match self {
            Self::Bash => ("bash", "wright", clap_complete::Shell::Bash),
            Self::Zsh => ("zsh", "_wright", clap_complete::Shell::Zsh),
            Self::Fish => ("fish", "wright.fish", clap_complete::Shell::Fish),
            Self::PowerShell => (
                "powershell",
                "_wright.ps1",
                clap_complete::Shell::PowerShell,
            ),
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        self.metadata().0
    }

    pub(crate) fn to_clap_shell(self) -> clap_complete::Shell {
        self.metadata().2
    }
}
