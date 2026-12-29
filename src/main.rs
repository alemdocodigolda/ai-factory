mod bootstrap;
mod doctor;
use bootstrap::local_task::USAGE as TASK;
use std::{env, ffi::OsString, process::ExitCode};

fn main() -> ExitCode {
    match bootstrap::setup::limit(env::args_os().skip(1).collect()) {
        Ok(args) => route(args.into_iter()),
        Err(error) => {
            eprintln!("Comando recusado. {error}");
            ExitCode::FAILURE
        }
    }
}

fn route(mut args: std::vec::IntoIter<OsString>) -> ExitCode {
    let usage = "factory doctor [--lang pt|en] [--github]\nfactory discover --project <dir>\nfactory align --project <dir> [--decisions <path> [--approve <review-sha256>]]\nfactory explain --project <dir> --run <id>\nfactory board --project <dir> [--run <id>] [--lang pt|en] [--watch]\nfactory agents list\nfactory roles list\nfactory teams show <default|full>\nfactory eligible <plan|divide|qa|run> <role> <goal|paths|map|source|diff> --allow <routes> --limit <routes> [--worker <name>] [--model <id>] (--preset <name> | --team <path>)...\nfactory select --approve <selection-sha256> <preview-arguments>\nfactory preview <plan|qa|run> --lang pt|en --baseline full|default --max-calls <n> --allow <routes> --limit <routes> [--defaults] [--require-security] [--alignment <sha256>] [--model <role=id>]... [--recommend <role> <workload> --left <manifest> --right <manifest> --prefer cost|duration]... [--guidance <task> <approval-sha256> <plan> <current> <proposed>] [--issue-file <path>] [--attempt <id>] [--max-cost <amount>] -- <stage arguments>\nfactory recommend <planned|manual> --allow <routes> --limit <routes> [--require <role>]... [--require-security] [--independent-review] [--preset <name> | --team <path>]\nfactory recommend model <stage> <role> <rust|node> <workload> --allow <routes> --limit <routes> (--preset <name> | --team <path>) --left <manifest> --right <manifest> --prefer cost|duration|manual [--model <id>]\nfactory compare --project <dir> --baseline <selection-sha256> --candidate <selection-sha256>\nfactory guidance --plan <path> --left <current> --right <proposed> [--approve <review-sha256> | --decline <review-sha256>]\nfactory guidance --project <dir> --withdraw <approval-sha256>\nfactory compare --role engineer|qa|reviewer --left <manifest> --right <manifest>\nfactory compare --guidance <plan> --left <current-manifest> --right <proposed-manifest> [--track]\nfactory evaluate outcome --attempt <id>\nfactory evaluate process --attempt <id>\nfactory trial --case <id> --version 1 --role <role> --adapter <id> --max-calls 1 [--model <id>] [--keep-test | --guidance <plan> current|proposed] [--attempt <id> --approve <sha256>]\nfactory trial verify --attempt <id> --assertion <line> [--approve <sha256>]\nfactory replay --all\nfactory replay --case <id> --version <number>\nfactory plan --project <dir> --profile rust|node (--preset full | --team <path>) (--issue <number> | --local-task <id>)\nfactory qa --project <dir> (--preset full | --team <path>) --plan <id> --approve <plan-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) [--require-security] [--retry] --plan <id> --approve <review-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) [--require-security] [--retry] --accept <test> --file <src> [--file <src> | --create <src>]... (\"<goal>\" | --issue <number>)\nfactory chain --project <dir> (--preset default|full | --team <path>) --plan <path> [--approve <review-sha256>]\nfactory chain --project <dir> (--preset full | --team <path>) --divide <task-id> --profile rust|node [--approve <review-sha256>]\nfactory chain --project <dir> --status <review-sha256>\nfactory decide --project <dir> --run <id> --gate review --choice approve|decline|changes --confirm <sha256>\nfactory qa verify --project <dir> --plan <id> --approve <review-sha256> --case <path> --approve-case <case-sha256>\nfactory deliver --project <dir> --run <id> --approve <report-sha256> --commit --push --draft-pr\nfactory run --project . --agent <id> \"Implementa factory version\"";
    let usage = format!(
        "{}\n{usage}\nfactory deliver --project <dir> --run <id> --approve <report-sha256> --local-branch --commit",
        bootstrap::setup::USAGE
    );
    let invalid = || {
        eprintln!("{usage}\n{TASK}\n{}", bootstrap::feedback::USAGE);
        ExitCode::from(2)
    };
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some(cmd @ ("discover" | "setup" | "board" | "feedback")) => {
            return local(cmd, args.as_slice());
        }
        Some(cmd @ ("task" | "plan" | "qa")) => return bootstrap::plan(cmd, args.as_slice()),
        Some(cmd @ ("decide" | "deliver" | "guidance" | "align" | "chain")) => {
            return bootstrap::approval(cmd, args.as_slice());
        }
        Some(
            cmd @ ("run" | "replay" | "trial" | "evaluate" | "compare" | "preview" | "select"),
        ) => {
            return bootstrap::start(cmd, args.collect());
        }
        Some("doctor") => {}
        command => {
            return info(
                command.unwrap_or_default(),
                args.as_slice(),
                &format!("{usage}\n{TASK}"),
            )
            .unwrap_or_else(invalid);
        }
    }
    let Some((en, online)) = options(args) else {
        return invalid();
    };
    doctor::run(en, online);
    ExitCode::SUCCESS
}

fn local(command: &str, args: &[OsString]) -> ExitCode {
    match command {
        "discover" => bootstrap::discover(args),
        "setup" => bootstrap::setup::start(args),
        "board" => bootstrap::board(args),
        _ => bootstrap::feedback::start(args),
    }
}

fn info(command: &str, args: &[OsString], usage: &str) -> Option<ExitCode> {
    match (command, args) {
        ("recommend", _) => return Some(bootstrap::recommend(args)),
        ("explain", _) => return Some(bootstrap::explain(args)),
        ("eligible", _) => return Some(bootstrap::eligible(args)),
        ("agents", [action]) if action == "list" => return Some(bootstrap::agents()),
        ("--help", _) => println!("{usage}\n{}", bootstrap::feedback::USAGE),
        ("roles", [action]) if action == "list" => print!("{}", bootstrap::roles::list()),
        ("teams", [action, preset]) if action == "show" => {
            print!("{}", bootstrap::roles::template(preset.to_str()?)?)
        }
        _ => return None,
    }
    Some(ExitCode::SUCCESS)
}

fn options(mut args: impl Iterator<Item = OsString>) -> Option<(bool, bool)> {
    let mut en = false;
    let mut online = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--github") => online = true,
            Some("--lang") => match args.next().as_deref().and_then(|a| a.to_str()) {
                Some("en") => en = true,
                Some("pt") => en = false,
                _ => return None,
            },
            _ => return None,
        }
    }
    Some((en, online))
}
