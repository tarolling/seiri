use clap::{Args, Parser, Subcommand, crate_version};
use indicatif::{ProgressBar, ProgressStyle};
use seiri_cli::core::defs::{GraphNode, Language};
use seiri_cli::core::resolvers::GraphBuilder;
use seiri_cli::diff::{self, CheckRules};
use seiri_cli::discovery::{WalkOptions, detect_project_languages, walk_directory_reporting};
use seiri_cli::export::{self, ExportFormat};
use seiri_cli::parsers;
use seiri_cli::report::GraphReport;
use seiri_cli::update;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Projects at or below this many files parse faster than a progress bar is
/// worth drawing.
const PROGRESS_BAR_MIN_FILES: usize = 10;

const EXAMPLES: &str = "\
Examples:
  seiri                                 Open the GUI on the current directory
  seiri --path ~/src/my-project         Open the GUI on another project
  seiri export graph.svg --path .       Export the graph to an image
  seiri export graph.json --path .      Export the graph and its metrics as JSON
  seiri check --baseline graph.json --fail-on-new-cycles
                                        Fail if the graph gained an import cycle
  seiri update                          Update to the latest release";

#[derive(Parser)]
#[command(name = "seiri", about, after_help = EXAMPLES)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    global: GlobalArgs,
    /// Show version information
    #[arg(short = 'V', long = "version")]
    version: bool,
}

// Options shared by every subcommand. A plain comment, so clap does not use it as
// the help text for `seiri` itself.
#[derive(Args)]
struct GlobalArgs {
    /// Project directory or file to analyze [default: current directory]
    #[arg(long, global = true, value_name = "PATH")]
    path: Option<PathBuf>,
    /// Enable verbose output
    #[arg(short, long, global = true)]
    verbose: bool,
    /// Ignore .gitignore files
    #[arg(long, global = true)]
    no_gitignore: bool,
    /// Include vendored dependencies, such as node_modules and third-party sources
    #[arg(long, global = true)]
    include_vendored: bool,
    /// Parse every file from scratch instead of reusing unchanged results from the cache
    #[arg(long, global = true)]
    no_cache: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Export the graph to an image or a JSON report
    Export(ExportArgs),
    /// Compare the graph with a baseline JSON report, failing on broken rules
    Check(CheckArgs),
    /// Update the binary to the latest GitHub release
    Update,
}

#[derive(Args)]
struct ExportArgs {
    /// File to write; its extension picks the format
    #[arg(value_name = "*.png | *.svg | *.jpg | *.jpeg | *.json")]
    output: String,
    /// Overwrite the output file without prompting if it already exists
    #[arg(short, long)]
    force: bool,
}

#[derive(Args)]
struct CheckArgs {
    /// JSON report to compare against, written by `seiri export <FILE>.json`
    #[arg(long, value_name = "FILE")]
    baseline: PathBuf,
    /// Fail when the graph has an import cycle the baseline did not
    #[arg(long)]
    fail_on_new_cycles: bool,
    /// Fail when Louvain modularity drops by more than this
    #[arg(long, value_name = "AMOUNT", value_parser = non_negative)]
    max_modularity_drop: Option<f64>,
    /// Fail when directory modularity drops by more than this
    #[arg(long, value_name = "AMOUNT", value_parser = non_negative)]
    max_directory_modularity_drop: Option<f64>,
    /// List files whose betweenness rose by at least this much
    #[arg(long, value_name = "AMOUNT", value_parser = non_negative, default_value_t = 0.1)]
    betweenness_threshold: f64,
}

impl CheckArgs {
    fn rules(&self) -> CheckRules {
        CheckRules {
            fail_on_new_cycles: self.fail_on_new_cycles,
            max_modularity_drop: self.max_modularity_drop,
            max_directory_modularity_drop: self.max_directory_modularity_drop,
        }
    }
}

/// Parses a finite number of 0 or more.
fn non_negative(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(number) if number.is_finite() && number >= 0.0 => Ok(number),
        _ => Err(format!("expected a number of 0 or more, got `{value}`")),
    }
}

impl Cli {
    fn validate(&self) -> Result<(), String> {
        if let Some(project_path) = &self.global.path
            && !project_path.exists()
        {
            return Err(format!(
                "The specified project path does not exist: {:?}",
                project_path
            ));
        }

        if let Some(Command::Export(export)) = &self.command {
            let name = &export.output;
            if name.trim().is_empty() {
                return Err("Output filename cannot be empty".into());
            }
            if name.contains(std::path::MAIN_SEPARATOR) {
                return Err("Output filename cannot contain path separators".into());
            }
            ExportFormat::from_path(Path::new(name))?;
        }

        if let Some(Command::Check(check)) = &self.command
            && !check.baseline.exists()
        {
            return Err(format!(
                "The baseline report does not exist: {}",
                check.baseline.display()
            ));
        }

        Ok(())
    }
}

/// A project's resolved dependency graph, ready to display or export.
struct ProjectGraph {
    root: PathBuf,
    graph_nodes: Vec<GraphNode>,
    detected_languages: HashSet<Language>,
}

/// How a successful run ended.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Success,
    /// `seiri check` found a broken rule.
    ChecksFailed,
}

/// Exit code for an error. `check` uses 2, so CI can tell errors from broken rules (1).
fn error_exit_code(command: &Option<Command>) -> i32 {
    if matches!(command, Some(Command::Check(_))) {
        2
    } else {
        1
    }
}

const OLD_SYNTAX_HINT: &str = "\
hint: the project path is now a flag and exports are a subcommand:
  seiri --path <PATH>                   instead of  seiri <PATH>
  seiri export <FILE> --path <PATH>     instead of  seiri <PATH> <FILE>";

/// Returns a migration hint when `error` looks like the old positional syntax.
fn old_syntax_hint(error: &clap::Error) -> Option<&'static str> {
    (error.kind() == clap::error::ErrorKind::InvalidSubcommand).then_some(OLD_SYNTAX_HINT)
}

/// Parses the command line, exiting with clap's usage error when it is invalid.
fn parse_args() -> Cli {
    Cli::try_parse().unwrap_or_else(|error| {
        let _ = error.print();
        if let Some(hint) = old_syntax_hint(&error) {
            eprintln!("\n{hint}");
        }
        std::process::exit(error.exit_code())
    })
}

fn main() {
    let args = parse_args();
    let error_code = error_exit_code(&args.command);

    if let Err(msg) = args.validate() {
        eprintln!("Error: {msg}");
        std::process::exit(error_code);
    }

    let verbose = args.global.verbose;
    let already_updating = matches!(args.command, Some(Command::Update));

    match run(args) {
        Ok(outcome) => {
            if verbose && outcome == Outcome::Success {
                println!("Operation completed successfully.");
            }
            if !already_updating {
                update::notify_if_update_available();
            }
            if outcome == Outcome::ChecksFailed {
                std::process::exit(1);
            }
        }
        Err(msg) => {
            eprintln!("Error: {msg}");
            std::process::exit(error_code);
        }
    }
}

/// Parses every detected file in parallel, warning about the files it could not parse.
///
/// A `cache` lets unchanged files skip parsing entirely; without one, every
/// file is parsed from scratch. The cache is handed back so a caller can see
/// what it was worth.
fn parse_project_files(
    language_files: &HashMap<PathBuf, Language>,
    mut cache: Option<parsers::ParseCache>,
    verbose: bool,
) -> (parsers::ParseOutcome, Option<parsers::ParseCache>) {
    let progress = if !verbose && language_files.len() > PROGRESS_BAR_MIN_FILES {
        let bar = ProgressBar::new(language_files.len() as u64);
        bar.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{bar:40.cyan/blue}] {pos}/{len} {elapsed}")
                .expect("progress bar template is valid"),
        );
        bar
    } else {
        // A hidden bar keeps this branch-free: advancing it is a no-op.
        ProgressBar::hidden()
    };

    let outcome = match cache.as_mut() {
        Some(cache) => {
            parsers::parse_all_parallel_cached(language_files, cache, || progress.inc(1))
        }
        None => parsers::parse_all_parallel(language_files, || progress.inc(1)),
    };
    progress.finish_with_message("parsing complete");

    // Writing the cache is what makes the next run cheap, so it happens
    // whether or not anything is being reported. A cache seiri cannot write
    // is not a failure: the scan worked, and the next run simply parses again.
    if let Some(cache) = cache.as_mut() {
        let written = cache.save();
        if cache.is_dirty() {
            eprintln!("Note: could not write the parse cache; the next run will parse again");
        } else if verbose {
            match &written {
                Some(path) => println!("Wrote parse cache: {}", path.display()),
                // Nothing was stale, so the file on disk is already correct.
                None => println!("Parse cache unchanged: {}", cache.path().display()),
            }
        }

        if verbose {
            println!(
                "Reused {} of {} parsed files from the cache",
                cache.hits(),
                language_files.len()
            );
        }
    }

    if let Some(warning) = unparsed_files_warning(outcome.failed(), verbose) {
        eprintln!("{warning}");
    }

    if verbose {
        let mut parsed_paths: Vec<&PathBuf> = outcome.nodes().keys().collect();
        parsed_paths.sort();
        for path in parsed_paths {
            let language = language_files
                .get(path)
                .map(Language::to_string)
                .unwrap_or("unknown");
            eprintln!("Parsed {language} file: {}", path.display());
        }
    }

    (outcome, cache)
}

/// How many unparsed files are listed when not running verbosely.
const UNPARSED_FILES_LISTED: usize = 5;

/// Describes the files that could not be parsed, or `None` when every file parsed.
///
/// Lists a sample of the paths unless `verbose`, which lists all of them.
fn unparsed_files_warning(failed: &[PathBuf], verbose: bool) -> Option<String> {
    if failed.is_empty() {
        return None;
    }

    let listed = if verbose {
        failed.len()
    } else {
        failed.len().min(UNPARSED_FILES_LISTED)
    };

    let mut warning = format!(
        "Warning: {} file(s) could not be read or parsed, so they are missing from the graph",
        failed.len()
    );
    for path in &failed[..listed] {
        warning.push_str(&format!("\n  {}", path.display()));
    }
    if listed < failed.len() {
        warning.push_str(&format!(
            "\n  ... and {} more (pass --verbose to list them all)",
            failed.len() - listed
        ));
    }

    Some(warning)
}

fn run(args: Cli) -> Result<Outcome, String> {
    let Cli {
        command,
        global,
        version,
    } = args;

    if version {
        println!("{}", version_string());
        return Ok(Outcome::Success);
    }

    match command {
        Some(Command::Update) => update::run_self_update(global.verbose)?,
        Some(Command::Export(ExportArgs { output, force })) => {
            let project = build_project_graph(&global)?;
            export_project(&project, Path::new(&output), force, global.verbose)?;
        }
        Some(Command::Check(check)) => return check_project(&global, &check),
        None => launch_gui(build_project_graph(&global)?)?,
    }
    Ok(Outcome::Success)
}

/// Compares the project's graph with the baseline report and prints the differences.
fn check_project(global: &GlobalArgs, check: &CheckArgs) -> Result<Outcome, String> {
    let baseline = read_baseline(&check.baseline)?;
    let project = build_project_graph(global)?;
    let current = GraphReport::build(&project.graph_nodes, &project.root);

    let changes = diff::diff(&baseline, &current, check.betweenness_threshold);
    print!("{changes}");

    let rules = check.rules();
    let violations = rules.evaluate(&changes);
    if !violations.is_empty() {
        println!("\nCheck failed:");
        for violation in &violations {
            println!("  {violation}");
        }
        return Ok(Outcome::ChecksFailed);
    }
    if rules != CheckRules::default() {
        println!("\nAll checks passed.");
    }
    Ok(Outcome::Success)
}

fn read_baseline(path: &Path) -> Result<GraphReport, String> {
    let json = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read baseline {}: {e}", path.display()))?;
    GraphReport::from_json(&json).map_err(|e| format!("{}: {e}", path.display()))
}

/// Discovers, parses, and resolves the project selected by `global`.
fn build_project_graph(global: &GlobalArgs) -> Result<ProjectGraph, String> {
    let verbose = global.verbose;
    let root = resolve_project_path(global.path.as_deref())?;

    if verbose {
        println!("Processing path: {}", root.display());
    }

    let mut language_files: HashMap<PathBuf, Language> = HashMap::new();
    let walk = walk_directory_reporting(
        &root,
        WalkOptions {
            no_gitignore: global.no_gitignore,
            include_vendored: global.include_vendored,
        },
    );
    if let Some(notice) = skipped_vendored_notice(&walk.skipped_vendored, verbose) {
        println!("{notice}");
    }
    let files_to_process = walk.files;
    let detected_languages = detect_project_languages(&files_to_process, &mut language_files)
        .ok_or_else(|| "No supported language files found in the project".to_string())?;

    // Parse files and collect Nodes, indexed by file path
    let cache = if global.no_cache {
        None
    } else {
        parsers::ParseCache::load(&root)
    };
    if verbose && !global.no_cache && cache.is_none() {
        println!("No cache directory available; every file will be parsed.");
    }
    let (outcome, _cache) = parse_project_files(&language_files, cache, verbose);
    let node_map = outcome.into_nodes();

    let mut graph_builder = GraphBuilder::new();
    let graph_nodes = graph_builder.build_graph_edges(&node_map, &root);

    if verbose {
        print_resolved_nodes(&graph_nodes);
    }

    Ok(ProjectGraph {
        root,
        graph_nodes,
        detected_languages,
    })
}

/// The notice for the vendored directories a walk left out, or `None` when it
/// skipped none or the run is not verbose.
///
/// A first-party folder can carry one of those names, so the skipped ones are
/// named rather than vanishing from the graph without a word.
fn skipped_vendored_notice(dirs: &[PathBuf], verbose: bool) -> Option<String> {
    if !verbose || dirs.is_empty() {
        return None;
    }

    let mut notice = format!(
        "Skipped {} vendored director{} (pass --include-vendored to analyze them):",
        dirs.len(),
        if dirs.len() == 1 { "y" } else { "ies" }
    );
    for dir in dirs {
        notice.push_str(&format!("\n  {}", dir.display()));
    }

    Some(notice)
}

fn print_resolved_nodes(graph_nodes: &[GraphNode]) {
    println!("\nResolved {} nodes with connections:", graph_nodes.len());
    for gnode in graph_nodes {
        println!(
            "  {} ({:?}):",
            gnode.data().file().file_name().unwrap().to_string_lossy(),
            gnode.data().language(),
        );
        println!("    Functions: {}", gnode.data().functions().len());
        println!("    Containers: {}", gnode.data().containers().len());
        println!("    Imports: {}", gnode.data().imports().len());
        println!("    Dependencies: {}", gnode.edges().len());

        if !gnode.edges().is_empty() {
            println!("    Depends on:");
            for edge in gnode.edges() {
                println!("      -> {}", edge.file_name().unwrap().to_string_lossy());
            }
        }
        println!();
    }
}

/// Writes the project's graph to `output`, in the format its extension names.
fn export_project(
    project: &ProjectGraph,
    output: &Path,
    force: bool,
    verbose: bool,
) -> Result<(), String> {
    let format = ExportFormat::from_path(output)?;
    confirm_overwrite(output, force, &mut io::stdin().lock())?;
    if verbose {
        println!("Exporting graph to {format}: {}", output.display());
    }
    export::export_graph(
        format,
        &project.graph_nodes,
        &project.root,
        output,
        project.detected_languages.clone(),
    )
    .map_err(|e| format!("Failed to export {format}: {e}"))?;
    if verbose {
        println!("Successfully exported to {}", output.display());
    }
    Ok(())
}

#[cfg(not(test))]
fn launch_gui(project: ProjectGraph) -> Result<(), String> {
    seiri_cli::gui::run_gui(project.graph_nodes, &project.root)
        .map_err(|e| format!("Failed to launch GUI: {e}"))
}

/// Tests exercise everything up to the window, which they cannot open.
#[cfg(test)]
fn launch_gui(_project: ProjectGraph) -> Result<(), String> {
    Ok(())
}

/// The text printed by `--version`.
fn version_string() -> String {
    format!("seiri | version {}", crate_version!())
}

/// Checks whether `path` already exists and, if so, either rejects the export outright
/// (when `force` is true, overwriting is allowed unconditionally) or asks the user to
/// confirm the overwrite via `reader`. Returns an error if the user declines or `force`
/// is not set and confirmation is not given.
fn confirm_overwrite<R: BufRead>(path: &Path, force: bool, reader: &mut R) -> Result<(), String> {
    if force || !path.exists() {
        return Ok(());
    }

    eprint!(
        "Warning: output file {} already exists. Overwrite? [y/N]: ",
        path.display()
    );
    io::stderr().flush().map_err(|e| e.to_string())?;

    let mut input = String::new();
    reader
        .read_line(&mut input)
        .map_err(|e| format!("Failed to read confirmation: {e}"))?;

    match input.trim().to_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(format!(
            "Aborted: not overwriting existing file {} (use --force to skip this prompt)",
            path.display()
        )),
    }
}

/// Returns the absolute project path, defaulting to the current directory.
fn resolve_project_path(provided: Option<&Path>) -> Result<PathBuf, String> {
    match provided {
        // `dunce` avoids the `\\?\` verbatim prefix std adds on Windows.
        Some(path) => {
            dunce::canonicalize(path).map_err(|e| format!("Failed to canonicalize path: {e}"))
        }
        None => {
            std::env::current_dir().map_err(|e| format!("Failed to get current directory: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seiri_cli::core::defs::FileNode;
    use seiri_cli::discovery::walk_directory;
    use seiri_cli::layout::{self, Layout};
    use seiri_cli::parsers::cpp::parse_cpp_file;
    use seiri_cli::report::GraphReport;
    use std::fs;
    use std::fs::File;
    use std::io::Cursor;
    use tempfile::TempDir;

    #[test]
    fn test_resolve_project_path_is_absolute() {
        let temp_dir = TempDir::new().unwrap();
        let resolved = resolve_project_path(Some(temp_dir.path())).unwrap();
        assert!(resolved.is_absolute());
    }

    #[cfg(windows)]
    #[test]
    fn test_resolve_project_path_has_no_verbatim_prefix() {
        let temp_dir = TempDir::new().unwrap();
        let resolved = resolve_project_path(Some(temp_dir.path())).unwrap();
        assert!(
            !resolved.to_string_lossy().starts_with(r"\\?\"),
            "unexpected verbatim prefix: {}",
            resolved.display()
        );
    }

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("seiri").chain(args.iter().copied()))
            .unwrap_or_else(|e| panic!("{args:?} should parse: {e}"))
    }

    fn parse_error(args: &[&str]) -> clap::Error {
        match Cli::try_parse_from(std::iter::once("seiri").chain(args.iter().copied())) {
            Ok(_) => panic!("{args:?} should be rejected"),
            Err(e) => e,
        }
    }

    fn path_arg(path: &Path) -> &str {
        path.to_str().expect("temp paths are valid UTF-8")
    }

    #[test]
    fn bare_invocation_opens_the_gui_on_the_current_directory() {
        let args = parse(&[]);
        assert!(args.command.is_none());
        assert!(args.global.path.is_none());
    }

    #[test]
    fn path_flag_sets_the_project_path() {
        let args = parse(&["--path", "some/project"]);
        assert!(args.command.is_none());
        assert_eq!(args.global.path, Some(PathBuf::from("some/project")));
    }

    #[test]
    fn positional_project_path_is_rejected() {
        parse_error(&["some/project"]);
        parse_error(&["some/project", "graph.svg"]);
        parse_error(&["some/project", "gui"]);
    }

    #[test]
    fn old_positional_syntax_gets_a_migration_hint() {
        for argv in [&["some/project"][..], &[".", "graph.svg"], &[".", "gui"]] {
            let hint = old_syntax_hint(&parse_error(argv)).expect("hint expected");
            assert!(hint.contains("--path"), "{hint}");
            assert!(hint.contains("seiri export"), "{hint}");
        }
    }

    #[test]
    fn other_parse_errors_get_no_migration_hint() {
        assert!(old_syntax_hint(&parse_error(&["export"])).is_none());
        assert!(old_syntax_hint(&parse_error(&["--bogus"])).is_none());
    }

    #[test]
    fn help_describes_seiri_rather_than_the_shared_options() {
        use clap::CommandFactory;
        let about = Cli::command().get_about().map(ToString::to_string);
        assert_eq!(about.as_deref(), Some(env!("CARGO_PKG_DESCRIPTION")));
    }

    #[test]
    fn export_takes_an_output_file() {
        let Some(Command::Export(export)) = parse(&["export", "graph.svg"]).command else {
            panic!("expected the export subcommand");
        };
        assert_eq!(export.output, "graph.svg");
        assert!(!export.force);
    }

    #[test]
    fn export_requires_an_output_file() {
        parse_error(&["export"]);
    }

    #[test]
    fn global_flags_work_before_or_after_the_subcommand() {
        for argv in [
            ["--path", "p", "-v", "--no-gitignore", "export", "out.svg"],
            ["export", "out.svg", "--path", "p", "-v", "--no-gitignore"],
        ] {
            let args = parse(&argv);
            assert_eq!(args.global.path, Some(PathBuf::from("p")), "{argv:?}");
            assert!(args.global.verbose, "{argv:?}");
            assert!(args.global.no_gitignore, "{argv:?}");
            assert!(matches!(args.command, Some(Command::Export(_))), "{argv:?}");
        }
    }

    #[test]
    fn include_vendored_is_a_global_flag() {
        assert!(!parse(&[]).global.include_vendored);
        assert!(parse(&["--include-vendored"]).global.include_vendored);
        assert!(
            parse(&["export", "out.svg", "--include-vendored"])
                .global
                .include_vendored
        );
    }

    #[test]
    fn no_cache_is_a_global_flag() {
        assert!(!parse(&[]).global.no_cache);
        assert!(parse(&["--no-cache"]).global.no_cache);
        assert!(parse(&["export", "out.svg", "--no-cache"]).global.no_cache);
    }

    #[test]
    fn force_flag_belongs_to_export() {
        for flag in ["-f", "--force"] {
            let Some(Command::Export(export)) = parse(&["export", "out.svg", flag]).command else {
                panic!("expected the export subcommand");
            };
            assert!(export.force);
        }
        parse_error(&["--force"]);
    }

    #[test]
    fn update_is_a_subcommand() {
        let args = parse(&["update", "-v"]);
        assert!(matches!(args.command, Some(Command::Update)));
        assert!(args.global.verbose);
        assert!(args.validate().is_ok());
        parse_error(&["--update"]);
    }

    fn check_args(args: &[&str]) -> CheckArgs {
        match parse(args).command {
            Some(Command::Check(check)) => check,
            _ => panic!("expected the check subcommand"),
        }
    }

    #[test]
    fn check_takes_a_baseline_and_failure_rules() {
        let check = check_args(&[
            "check",
            "--baseline",
            "base.json",
            "--fail-on-new-cycles",
            "--max-modularity-drop",
            "0.05",
            "--max-directory-modularity-drop",
            "0.1",
            "--betweenness-threshold",
            "0.2",
        ]);

        assert_eq!(check.baseline, PathBuf::from("base.json"));
        assert_eq!(check.betweenness_threshold, 0.2);
        assert_eq!(
            check.rules(),
            CheckRules {
                fail_on_new_cycles: true,
                max_modularity_drop: Some(0.05),
                max_directory_modularity_drop: Some(0.1),
            }
        );
    }

    #[test]
    fn check_rules_are_off_by_default() {
        let check = check_args(&["check", "--baseline", "base.json"]);

        assert_eq!(check.rules(), CheckRules::default());
        assert_eq!(check.betweenness_threshold, 0.1);
    }

    #[test]
    fn check_requires_a_baseline() {
        parse_error(&["check"]);
    }

    #[test]
    fn check_limits_must_be_non_negative_numbers() {
        for value in ["-0.1", "abc", "NaN", "inf"] {
            let flag = format!("--max-modularity-drop={value}");
            parse_error(&["check", "--baseline", "b.json", &flag]);
            let flag = format!("--betweenness-threshold={value}");
            parse_error(&["check", "--baseline", "b.json", &flag]);
        }
    }

    #[test]
    fn validate_rejects_a_missing_baseline() {
        let temp_dir = TempDir::new().unwrap();
        let missing = temp_dir.path().join("missing.json");

        let error = parse(&["check", "--baseline", path_arg(&missing)])
            .validate()
            .unwrap_err();
        assert!(error.contains("does not exist"), "{error}");
    }

    #[test]
    fn check_errors_exit_with_a_different_code_than_failed_rules() {
        let check = parse(&["check", "--baseline", "b.json"]).command;
        assert_eq!(error_exit_code(&check), 2);
        assert_eq!(error_exit_code(&parse(&["export", "out.svg"]).command), 1);
        assert_eq!(error_exit_code(&None), 1);
    }

    #[test]
    fn check_fails_on_a_new_cycle_only_when_asked_to() {
        let temp_dir = TempDir::new().unwrap();
        let project_dir = temp_dir.path().join("project");
        fs::create_dir(&project_dir).unwrap();
        fs::write(project_dir.join("a.py"), "import b\n").unwrap();
        fs::write(project_dir.join("b.py"), "def f():\n    return 1\n").unwrap();

        let baseline = temp_dir.path().join("baseline.json");
        let global = parse(&["--path", path_arg(&project_dir), "--no-cache"]).global;
        export_project(
            &build_project_graph(&global).unwrap(),
            &baseline,
            false,
            false,
        )
        .unwrap();

        let check = |extra: &[&str]| {
            let mut argv = vec![
                "check",
                "--baseline",
                path_arg(&baseline),
                "--path",
                path_arg(&project_dir),
                "--no-cache",
            ];
            argv.extend_from_slice(extra);
            run(parse(&argv)).unwrap()
        };

        assert_eq!(check(&["--fail-on-new-cycles"]), Outcome::Success);

        fs::write(project_dir.join("b.py"), "import a\n").unwrap();

        assert_eq!(check(&[]), Outcome::Success);
        assert_eq!(check(&["--fail-on-new-cycles"]), Outcome::ChecksFailed);
    }

    #[test]
    fn check_reports_an_unreadable_baseline() {
        let temp_dir = TempDir::new().unwrap();
        let baseline = temp_dir.path().join("baseline.json");
        fs::write(&baseline, "not json").unwrap();
        fs::write(temp_dir.path().join("a.py"), "").unwrap();

        let error = run(parse(&[
            "check",
            "--baseline",
            path_arg(&baseline),
            "--path",
            path_arg(temp_dir.path()),
        ]))
        .unwrap_err();

        assert!(error.contains("Invalid graph report"), "{error}");
    }

    #[test]
    fn version_flag_still_parses() {
        assert!(parse(&["--version"]).version);
        assert!(parse(&["-V"]).version);
    }

    #[test]
    fn validate_rejects_a_missing_project_path() {
        let temp_dir = TempDir::new().unwrap();
        let missing = temp_dir.path().join("non_existent_dir_12345");

        let error = parse(&["--path", path_arg(&missing)])
            .validate()
            .unwrap_err();
        assert!(error.contains("does not exist"), "{error}");
    }

    #[test]
    fn validate_rejects_bad_export_file_names() {
        let cases = [
            ("graph.txt", "Unsupported output format"),
            (" ", "cannot be empty"),
        ];
        for (output, expected) in cases {
            let error = parse(&["export", output]).validate().unwrap_err();
            assert!(error.contains(expected), "{output:?}: {error}");
        }

        let nested = format!("out{}graph.svg", std::path::MAIN_SEPARATOR);
        let error = parse(&["export", &nested]).validate().unwrap_err();
        assert!(error.contains("path separators"), "{error}");
    }

    #[test]
    fn run_opens_the_gui_for_a_single_file() {
        let temp_dir = TempDir::new().unwrap();
        let temp_file = temp_dir.path().join("test_file.py");
        File::create(&temp_file).unwrap();

        // `--no-cache` keeps the run out of the developer's real cache directory.
        assert!(run(parse(&["--path", path_arg(&temp_file), "--no-cache"])).is_ok());
        assert!(run(parse(&["--path", path_arg(&temp_file), "-v", "--no-cache"])).is_ok());
    }

    #[test]
    fn run_fails_on_a_directory_without_supported_files() {
        let temp_dir = TempDir::new().unwrap();

        let error = run(parse(&["--path", path_arg(temp_dir.path())])).unwrap_err();
        assert!(error.contains("No supported language files"), "{error}");
    }

    #[test]
    fn run_defaults_to_the_current_directory() {
        assert!(run(parse(&["--no-cache"])).is_ok());
    }

    #[test]
    fn export_project_writes_the_requested_format() {
        let temp_dir = TempDir::new().unwrap();
        let project_dir = temp_dir.path().join("project");
        fs::create_dir(&project_dir).unwrap();
        fs::write(project_dir.join("a.py"), "import b\n").unwrap();
        fs::write(project_dir.join("b.py"), "def f():\n    return 1\n").unwrap();

        let global = parse(&["--path", path_arg(&project_dir), "--no-cache"]).global;
        let project = build_project_graph(&global).unwrap();
        assert!(project.root.is_absolute());
        assert_eq!(project.graph_nodes.len(), 2);

        let svg = temp_dir.path().join("graph.svg");
        export_project(&project, Path::new(&svg), false, false).unwrap();
        assert!(fs::read_to_string(&svg).unwrap().contains("<svg"));

        let jpeg = temp_dir.path().join("graph.jpeg");
        export_project(&project, Path::new(&jpeg), false, false).unwrap();
        assert_eq!(&fs::read(&jpeg).unwrap()[0..2], &[0xFF, 0xD8]);
        let json = temp_dir.path().join("graph.json");
        export_project(&project, &json, false, false).unwrap();
        let report = GraphReport::from_json(&fs::read_to_string(&json).unwrap()).unwrap();
        let paths: Vec<&str> = report.nodes.iter().map(|node| node.path.as_str()).collect();
        assert_eq!(paths, ["a.py", "b.py"]);
    }

    #[test]
    fn test_parse_project_files_parses_every_supported_file() {
        let temp_dir = TempDir::new().unwrap();
        let rust_file = temp_dir.path().join("lib.rs");
        File::create(&rust_file).unwrap();
        let rust_contents = "pub fn helper() -> u32 { 42 }\n";
        fs::write(&rust_file, rust_contents).unwrap();

        let python_file = temp_dir.path().join("script.py");
        fs::write(&python_file, "def main():\n    return 0\n").unwrap();

        let mut language_files: HashMap<PathBuf, Language> = HashMap::new();
        let files_to_process = walk_directory(
            temp_dir.path(),
            WalkOptions {
                no_gitignore: true,
                ..WalkOptions::new()
            },
        );
        detect_project_languages(&files_to_process, &mut language_files);

        let (parsed, cache) = parse_project_files(&language_files, None, false);

        assert!(cache.is_none(), "no cache was asked for");
        assert_eq!(parsed.nodes().len(), language_files.len());
        assert!(parsed.failed().is_empty());
        // LOC is counted as newlines plus one, since the last line may be unterminated.
        assert_eq!(
            parsed.nodes().get(&rust_file).map(|node| node.loc()),
            Some(rust_contents.matches('\n').count() as u32 + 1)
        );
    }

    #[test]
    fn version_string_names_the_seiri_binary() {
        assert_eq!(
            version_string(),
            format!("seiri | version {}", crate_version!())
        );
    }

    #[test]
    fn test_parse_project_files_reuses_the_cache_across_runs() {
        let temp_dir = TempDir::new().unwrap();
        let rust_file = temp_dir.path().join("lib.rs");
        fs::write(&rust_file, "pub fn helper() -> u32 { 42 }\n").unwrap();

        let mut language_files: HashMap<PathBuf, Language> = HashMap::new();
        let files_to_process = walk_directory(temp_dir.path(), WalkOptions::new());
        detect_project_languages(&files_to_process, &mut language_files);

        // an explicit directory keeps the test out of the user's real cache
        let cache_dir = temp_dir.path().join("cache");
        let first = parsers::ParseCache::load_from(temp_dir.path(), &cache_dir);
        let (cold, cache) = parse_project_files(&language_files, Some(first), false);
        assert_eq!(cold.nodes().len(), 1);
        assert_eq!(
            cache.expect("cache returned").hits(),
            0,
            "a cold run has no hits"
        );

        let second = parsers::ParseCache::load_from(temp_dir.path(), &cache_dir);
        let (warm, cache) = parse_project_files(&language_files, Some(second), false);
        assert_eq!(warm.nodes().len(), 1);
        assert_eq!(warm.nodes()[&rust_file].loc(), 2);
        assert_eq!(
            cache.expect("cache returned").hits(),
            1,
            "the file was reused"
        );
    }

    #[test]
    fn help_uses_the_seiri_binary_name() {
        use clap::CommandFactory;
        assert_eq!(Cli::command().get_name(), "seiri");
    }

    #[test]
    fn unparsed_files_warning_is_silent_when_every_file_parsed() {
        assert!(unparsed_files_warning(&[], false).is_none());
        assert!(unparsed_files_warning(&[], true).is_none());
    }

    #[test]
    fn unparsed_files_warning_counts_files_and_samples_paths() {
        let failed: Vec<PathBuf> = (0..8)
            .map(|i| PathBuf::from(format!("bad{i}.rs")))
            .collect();

        let warning = unparsed_files_warning(&failed, false).expect("warning expected");
        assert!(warning.contains("8 file(s)"));
        assert!(warning.contains("bad0.rs"));
        assert!(!warning.contains("bad7.rs"));
        assert!(warning.contains("... and 3 more"));

        let verbose = unparsed_files_warning(&failed, true).expect("warning expected");
        assert!(verbose.contains("bad7.rs"));
        assert!(!verbose.contains("more"));
    }

    #[test]
    fn a_verbose_run_reports_the_vendored_directories_it_skipped() {
        let dirs = [
            PathBuf::from("src/external"),
            PathBuf::from("site-packages"),
        ];

        let notice = skipped_vendored_notice(&dirs, true).expect("a verbose run reports them");

        assert!(
            notice.contains("Skipped 2 vendored directories"),
            "{notice}"
        );
        assert!(notice.contains("\n  src/external"), "{notice}");
        assert!(notice.contains("\n  site-packages"), "{notice}");
        assert!(notice.contains("--include-vendored"), "{notice}");
    }

    #[test]
    fn a_quiet_run_or_an_empty_walk_needs_no_vendored_notice() {
        assert!(skipped_vendored_notice(&[PathBuf::from("vendor")], false).is_none());
        assert!(skipped_vendored_notice(&[], true).is_none());
    }

    #[test]
    fn names_one_skipped_directory_in_the_singular() {
        let notice = skipped_vendored_notice(&[PathBuf::from("vendor")], true).unwrap();
        assert!(notice.contains("Skipped 1 vendored directory "), "{notice}");
    }

    #[test]
    fn walk_and_cache_flags_parse() {
        let args = parse(&[]).global;
        assert!(!args.no_gitignore);
        assert!(!args.include_vendored);
        assert!(!args.no_cache);

        assert!(parse(&["--no-gitignore"]).global.no_gitignore);
        assert!(parse(&["--include-vendored"]).global.include_vendored);
        assert!(parse(&["--no-cache"]).global.no_cache);

        // global flags are accepted after a subcommand too
        let args = parse(&["export", "graph.svg", "--include-vendored", "--no-cache"]).global;
        assert!(args.include_vendored);
        assert!(args.no_cache);
    }

    #[test]
    fn test_confirm_overwrite_allows_nonexistent_path() {
        let temp_dir = TempDir::new().unwrap();
        let output_path = temp_dir.path().join("does_not_exist.svg");
        let mut reader = Cursor::new(Vec::new());

        assert!(confirm_overwrite(&output_path, false, &mut reader).is_ok());
    }

    #[test]
    fn test_confirm_overwrite_force_skips_prompt() {
        let temp_dir = TempDir::new().unwrap();
        let output_path = temp_dir.path().join("existing.svg");
        File::create(&output_path).unwrap();
        // empty reader: if force didn't short-circuit, read_line would return an empty
        // string, which is treated as "no" and would cause an error
        let mut reader = Cursor::new(Vec::new());

        assert!(confirm_overwrite(&output_path, true, &mut reader).is_ok());
    }

    #[test]
    fn test_confirm_overwrite_prompt_accepts_yes() {
        let temp_dir = TempDir::new().unwrap();
        let output_path = temp_dir.path().join("existing.svg");
        File::create(&output_path).unwrap();
        let mut reader = Cursor::new(b"y\n".to_vec());

        assert!(confirm_overwrite(&output_path, false, &mut reader).is_ok());
    }

    #[test]
    fn test_confirm_overwrite_prompt_rejects_no() {
        let temp_dir = TempDir::new().unwrap();
        let output_path = temp_dir.path().join("existing.svg");
        File::create(&output_path).unwrap();
        let mut reader = Cursor::new(b"n\n".to_vec());

        let result = confirm_overwrite(&output_path, false, &mut reader);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Aborted"));
    }

    #[test]
    fn test_confirm_overwrite_prompt_defaults_to_no() {
        let temp_dir = TempDir::new().unwrap();
        let output_path = temp_dir.path().join("existing.svg");
        File::create(&output_path).unwrap();
        let mut reader = Cursor::new(b"\n".to_vec());

        assert!(confirm_overwrite(&output_path, false, &mut reader).is_err());
    }

    /// Test T019: Verify C++ nodes work with layout algorithms
    /// Creates a simple C++ project and tests Sugiyama, Circular, and
    /// Force-Directed layouts
    #[test]
    fn test_cpp_layout_sugiyama_circular_and_force_directed() {
        let temp_dir = TempDir::new().unwrap();

        // Create a simple C++ project with dependencies
        // header.h
        let header_path = temp_dir.path().join("header.h");
        File::create(&header_path).unwrap();
        fs::write(
            &header_path,
            "#ifndef HEADER_H\n#define HEADER_H\nvoid foo();\n#endif\n",
        )
        .unwrap();

        // math.h
        let math_header_path = temp_dir.path().join("math.h");
        File::create(&math_header_path).unwrap();
        fs::write(
            &math_header_path,
            "#ifndef MATH_H\n#define MATH_H\nint add(int a, int b);\n#endif\n",
        )
        .unwrap();

        // main.cpp depends on header.h and math.h
        let main_path = temp_dir.path().join("main.cpp");
        File::create(&main_path).unwrap();
        fs::write(
            &main_path,
            "#include \"header.h\"\n#include \"math.h\"\n\nint main() { foo(); return 0; }\n",
        )
        .unwrap();

        // util.cpp depends on header.h
        let util_path = temp_dir.path().join("util.cpp");
        File::create(&util_path).unwrap();
        fs::write(&util_path, "#include \"header.h\"\n\nvoid helper() {}\n").unwrap();

        // Parse all C++ files
        let mut language_files: HashMap<PathBuf, Language> = HashMap::new();
        let files_to_process = walk_directory(
            temp_dir.path(),
            WalkOptions {
                no_gitignore: true,
                ..WalkOptions::new()
            },
        );
        detect_project_languages(&files_to_process, &mut language_files);

        // Only process C++ files
        let cpp_files: Vec<_> = language_files
            .iter()
            .filter(|(_, lang)| **lang == Language::Cpp)
            .collect();
        assert!(
            cpp_files.len() >= 3,
            "Should have at least 3 C++ files, got {}",
            cpp_files.len()
        );

        // Parse files
        let mut node_map: HashMap<PathBuf, FileNode> = HashMap::new();
        for (file_path, _) in &cpp_files {
            if let Some(node) = parse_cpp_file(file_path) {
                node_map.insert((*file_path).clone(), node);
            }
        }

        assert!(!node_map.is_empty(), "Should have parsed C++ files");

        // Build graph
        let mut graph_builder = GraphBuilder::new();
        let graph_nodes = graph_builder.build_graph_edges(&node_map, temp_dir.path());
        assert!(
            !graph_nodes.is_empty(),
            "Graph should have nodes after building edges"
        );

        // Test that layout functions don't panic with C++ graphs
        let sugiyama_layout =
            layout::sugiyama::SugiyamaLayout::new(layout::sugiyama::SugiyamaConfig::default());
        let circular_layout =
            layout::circular::CircularLayout::new(layout::circular::CircularConfig::default());
        let force_directed_layout = layout::force_directed::ForceDirectedLayout::new(
            layout::force_directed::ForceDirectedConfig::default(),
        );

        // Create a simple graph to test layout
        let mut graph = petgraph::graph::Graph::new();
        for _ in 0..graph_nodes.len() {
            graph.add_node(());
        }
        // Add some edges based on graph_nodes
        for node in &graph_nodes {
            for _ in node.edges() {
                if graph.node_count() > 1 {
                    let n1 = petgraph::graph::NodeIndex::new(0);
                    let n2 = petgraph::graph::NodeIndex::new(
                        (1 % graph.node_count()).min(graph.node_count() - 1),
                    );
                    if !graph.contains_edge(n1, n2) {
                        graph.add_edge(n1, n2, ());
                    }
                }
            }
        }

        // Test Sugiyama layout
        let positions_sugiyama = sugiyama_layout.layout(&graph);
        assert!(
            !positions_sugiyama.is_empty(),
            "Sugiyama layout should produce positions"
        );

        // Test Circular layout
        let positions_circular = circular_layout.layout(&graph);
        assert!(
            !positions_circular.is_empty(),
            "Circular layout should produce positions"
        );

        // Test Force-Directed layout
        let positions_force_directed = force_directed_layout.layout(&graph);
        assert!(
            !positions_force_directed.is_empty(),
            "Force-directed layout should produce positions"
        );

        // Verify positions have valid coordinates
        for (x, y) in positions_sugiyama.values() {
            assert!(
                x.is_finite() && y.is_finite(),
                "Sugiyama layout position should have finite coordinates: ({}, {})",
                x,
                y
            );
        }

        for (x, y) in positions_circular.values() {
            assert!(
                x.is_finite() && y.is_finite(),
                "Circular layout position should have finite coordinates: ({}, {})",
                x,
                y
            );
        }

        for (x, y) in positions_force_directed.values() {
            assert!(
                x.is_finite() && y.is_finite(),
                "Force-directed layout position should have finite coordinates: ({}, {})",
                x,
                y
            );
        }
    }

    /// Test T020: Verify C++ Export (SVG, PNG, and JPEG)
    /// Tests that C++ graphs export correctly to SVG, PNG, and JPEG formats
    #[test]
    fn test_cpp_export_svg_and_png() {
        let temp_dir = TempDir::new().unwrap();
        let output_svg = temp_dir.path().join("test_output.svg");
        let output_png = temp_dir.path().join("test_output.png");
        let output_jpeg = temp_dir.path().join("test_output.jpg");

        // Create a simple C++ project with dependencies
        let header_path = temp_dir.path().join("base.h");
        File::create(&header_path).unwrap();
        fs::write(
            &header_path,
            "#ifndef BASE_H\n#define BASE_H\nvoid setup();\n#endif\n",
        )
        .unwrap();

        let util_path = temp_dir.path().join("util.cpp");
        File::create(&util_path).unwrap();
        fs::write(&util_path, "#include \"base.h\"\n\nvoid util_func() {}\n").unwrap();

        let main_path = temp_dir.path().join("main.cpp");
        File::create(&main_path).unwrap();
        fs::write(
            &main_path,
            "#include \"base.h\"\n#include \"util.cpp\"\n\nint main() { setup(); return 0; }\n",
        )
        .unwrap();

        // Parse files
        let mut language_files: HashMap<PathBuf, Language> = HashMap::new();
        let files_to_process = walk_directory(
            temp_dir.path(),
            WalkOptions {
                no_gitignore: true,
                ..WalkOptions::new()
            },
        );
        let detected_languages = detect_project_languages(&files_to_process, &mut language_files)
            .expect("Should detect languages");

        let mut node_map: HashMap<PathBuf, FileNode> = HashMap::new();
        for (file_path, lang) in &language_files {
            if lang == &Language::Cpp
                && let Some(node) = parse_cpp_file(file_path)
            {
                node_map.insert(file_path.clone(), node);
            }
        }

        assert!(!node_map.is_empty(), "Should have parsed C++ files");

        // Build graph
        let mut graph_builder = GraphBuilder::new();
        let graph_nodes = graph_builder.build_graph_edges(&node_map, temp_dir.path());
        assert!(
            !graph_nodes.is_empty(),
            "Graph should have nodes after building edges"
        );

        // Test SVG export
        let svg_result =
            export::export_graph_as_svg(&graph_nodes, &output_svg, detected_languages.clone());
        assert!(
            svg_result.is_ok(),
            "SVG export should succeed, got: {:?}",
            svg_result
        );
        assert!(output_svg.exists(), "SVG output file should be created");

        // Verify SVG content
        let svg_content = fs::read_to_string(&output_svg).expect("Should read SVG file");
        assert!(svg_content.contains("<svg"), "SVG should contain svg tag");
        assert!(svg_content.len() > 100, "SVG content should be substantial");

        // Test PNG export
        let png_result =
            export::export_graph_as_png(&graph_nodes, &output_png, detected_languages.clone());
        assert!(
            png_result.is_ok(),
            "PNG export should succeed, got: {:?}",
            png_result
        );
        assert!(output_png.exists(), "PNG output file should be created");

        // Verify PNG file has content
        let png_metadata = fs::metadata(&output_png).expect("Should read PNG metadata");
        assert!(
            png_metadata.len() > 100,
            "PNG file should have substantial size"
        );

        // Test JPEG export
        let jpeg_result =
            export::export_graph_as_jpeg(&graph_nodes, &output_jpeg, detected_languages);
        assert!(
            jpeg_result.is_ok(),
            "JPEG export should succeed, got: {:?}",
            jpeg_result
        );
        assert!(output_jpeg.exists(), "JPEG output file should be created");

        // Verify JPEG file has content and starts with the JPEG SOI marker
        let jpeg_bytes = fs::read(&output_jpeg).expect("Should read JPEG file");
        assert!(
            jpeg_bytes.len() > 100,
            "JPEG file should have substantial size"
        );
        assert_eq!(
            &jpeg_bytes[0..2],
            &[0xFF, 0xD8],
            "JPEG file should start with the SOI marker"
        );
    }
}
